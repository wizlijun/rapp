import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_presence.dart' show HostKind;
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/host_soul.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/host_onboard.dart';
import 'package:rapp/ui/host_avatar.dart';
import 'package:rapp/ui/host_cron_dialog.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/step_slider.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

/// The Host component of device dev1, as its list says it; a write at an old revision is stale.
class FakeComps extends ChangeNotifier implements ComponentsSource {
  FakeComps({this.on = true});
  bool on;
  String? status, reason, fix;
  int rev = 3;
  Map<String, dynamic> config = {
    'dir': '/Users/x/rapp/agent/dev1',
    'start': ['claude'],
    'name': 'host',
    'patrol': true,
    'say': {'every_minutes': 30, 'text': '看看进度'},
  };
  ComponentItem get item => ComponentItem(
      id: 'host',
      name: 'Host',
      on: on,
      status: status ?? (on ? 'running' : 'off'),
      reason: reason,
      fix: fix,
      configVersion: 1,
      rev: rev,
      config: config);
  @override
  String get deviceName => 'mini';
  @override
  String? get deviceId => 'dev1';
  @override
  List<ComponentItem>? get items => [item];
  @override
  bool get old => false;
  @override
  bool get offline => false;
  final sets = <Map<String, dynamic>?>[];
  final ons = <bool?>[];
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    sets.add(config);
    ons.add(on);
    if (rev != null && rev != this.rev) return ComponentSet(item, stale: true);
    if (config != null) this.config = config;
    if (on != null) this.on = on;
    this.rev++;
    notifyListeners();
    return ComponentSet(item);
  }

  /// What host_init's component step does: on, the directory, the bare tool, patrol on, the Host's name.
  void putToWork(String dir, String harness, String name) {
    config = {'dir': dir, 'start': [harness], 'patrol': true, 'name': name, 'say': ?config['say']};
    on = true;
    rev++;
    notifyListeners();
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

const hostToolsFixture = [
      {'program': 'claude', 'name': 'Claude Code', 'skills': '.claude/skills', 'found': true},
      {'program': 'codex', 'name': 'Codex', 'skills': 'AGENTS.md', 'found': true},
      {'program': 'opencode', 'name': 'OpenCode', 'skills': 'AGENTS.md', 'found': false},
      {'program': 'agy', 'name': 'Antigravity', 'skills': '.agents/skills', 'found': false},
    ];

class FakeLink implements HostSettingsLink {
  @override
  String oldWho(String deviceId) => '「mini」';

  /// 「职责」 for the page; null: none (the page shows neither 职责 nor 迷宫).
  @override
  HostRoles? roles;
  FakeLink({FakeComps? comps}) : comps = comps ?? FakeComps();
  final FakeComps comps;
  Map<String, dynamic>? config = hostConfig();
  Object? getError;

  /// What host_get adds about the patrol: the last round and the open asks.
  Map<String, dynamic> extra = {};
  Uint8List? picked;
  bool canPick = true;
  final hostSets = <Map>[];
  final inits = <Map>[];

  /// The profile host_set wrote in another directory.
  Map? movedProfile;
  final calls = <String>[];

  /// The Host's directory as the component sets it now.
  String get dir => '${comps.sets.lastOrNull?['dir'] ?? '/Users/x/rapp/agent/dev1'}';

  @override
  ComponentsSource? componentsOf(String deviceId) => comps;
  @override
  String deviceName(String deviceId) => 'mini';
  /// A device from before the table of AI tools.
  bool noTable = false;

  /// SOUL.md as host_get says it; null: a device from before the soul matrix.
  Map<String, dynamic>? soul = soulFixture({'autonomy': 2, 'brevity': 2});

  /// host_get answers once this completes, when set.
  Completer<void>? gate;

  /// MODELS.md as host_get says it; null: a device from before the model policy.
  Map<String, dynamic>? models = modelsFixture();

  /// CORE.md's 「## 范围」 as host_get says it; null: a device from before the directory.
  Map<String, dynamic>? scope = {'file': 'CORE.md', 'rev': 'c1', 'text': ''};

  /// What the Host writes into CORE.md just before the next write from the page (which then comes back stale).
  Map<String, dynamic>? scopeByHost;

  /// What the Host writes into MODELS.md just before the next write from the page (which then comes back stale).
  Map<String, dynamic>? modelsByHost;

  @override
  Future<Map<String, dynamic>> hostGet(String deviceId) async {
    if (gate case final g?) await g.future;
    if (getError != null) throw getError!;
    // Another directory has a rapp-host.json once it was put to work.
    final c = dir == '/Users/x/rapp/agent/dev1' ? config : (inits.isEmpty ? null : {'version': 1, 'profile': movedProfile ?? inits.last});
    return {'ok': true, 'dir': dir, 'config': c, 'rev': c == null ? null : 'r1', 'harnesses': ['claude', 'codex'], if (!noTable) 'tools': hostToolsFixture, 'soul': ?soul, 'cron': ?cron, 'models': ?models, 'scope': ?scope, ...extra};
  }

  @override
  Future<Map<String, dynamic>> hostSet(String deviceId, Map body) async {
    hostSets.add(body);
    if (body['models'] case final Map w) {
      if (modelsByHost case final h?) {
        models = h;
        modelsByHost = null;
      }
      final m = models!;
      if (w['rev'] != m['rev']) return {'ok': false, 'error': 'stale', 'models': m};
      final rows = w['rows'];
      models = {
        ...m,
        'rev': '${m['rev']}+',
        'rows': ?rows,
        'uses': ?w['uses'],
        if (rows != null) 'errors': [],
        'confirmed': w['confirm'] == true || (m['confirmed'] == true && rows == null),
        'draft': false,
      };
      return {'ok': true, 'models': models};
    }
    if (body['scope'] case final Map w) {
      if (scopeByHost case final h?) {
        scope = h;
        scopeByHost = null;
      }
      final s = scope!;
      if (w['rev'] != s['rev']) return {'ok': false, 'error': 'stale', 'scope': s};
      scope = {...s, 'rev': '${s['rev']}+', 'text': w['text']};
      return {'ok': true, 'scope': scope};
    }
    if (body['soul'] case final Map s) {
      final levels = {...(soul!['levels'] as Map), ...(s['levels'] as Map)};
      soul = {'file': 'SOUL.md', 'rev': 's2', 'levels': levels};
      return {'ok': true, 'soul': soul};
    }
    if (dir != '/Users/x/rapp/agent/dev1' && body['set'] is Map && body['set']['profile'] is Map) {
      movedProfile = {...body['set']['profile'] as Map, if (body['avatar'] != null) 'avatar': 'avatar.png'};
    }
    return {'ok': true, 'rev': 'r2'};
  }

  @override
  Future<Map<String, dynamic>> hostInit(String deviceId, Map body) async {
    inits.add(body);
    comps.putToWork('${body['dir']}', '${body['harness']}', '${body['name']}');
    return {'ok': true, 'steps': []};
  }

  /// What host_get says of the jobs (`cron`); null: an older service, which says nothing.
  Map<String, dynamic>? cron = {'rev': null, 'jobs': <Map<String, dynamic>>[]};
  final cronAsks = <Map>[];
  final approved = <String>[];

  @override
  Future<Map<String, dynamic>> hostCron(String deviceId, Map body) async {
    cronAsks.add(body);
    final c = cron!;
    if (body['act'] == 'put') {
      if (body['rev'] != (c['rev'] ?? '')) return {...c, 'ok': false, 'error': 'stale'};
      cron = {'rev': 'c${cronAsks.length}', 'jobs': [for (final j in body['jobs'] as List) {...(j as Map).cast<String, dynamic>(), 'approval': 'ok'}]};
    } else if (body['act'] == 'reject') {
      cron = {...c, 'jobs': [for (final j in c['jobs'] as List) j['id'] == body['job'] ? {...j as Map, 'enabled': false, 'approval': 'rejected'} : j]};
    }
    return {...cron!, 'ok': true};
  }

  @override
  Future<String?> approveHostCron(String deviceId, String job, String sig) async {
    approved.add('$job@$sig');
    return null;
  }

  /// What host_act got, and what it answers (in turn; ok once they run out).
  final acts = <Map>[];
  final actReplies = <Map<String, dynamic>>[];
  @override
  Future<Map<String, dynamic>> hostAct(String deviceId, Map body) async {
    acts.add(body);
    return actReplies.isNotEmpty ? actReplies.removeAt(0) : {'ok': true, 'act': body['act']};
  }

  HostKind? kind = HostKind.on;
  String? busy;
  final onboards = <String>[];
  final restarts = <String>[];
  final restartReplies = <HostActResult>[];
  @override
  Future<HostActResult?> onboardHost(String deviceId) async {
    onboards.add(deviceId);
    return const HostActResult(ok: true);
  }

  /// Held until completed, when set: a 重新上岗 still under way.
  Completer<HostActResult>? restartGate;

  @override
  Future<HostActResult?> restartHost(String deviceId) async {
    restarts.add(deviceId);
    if (restartGate case final g?) return g.future;
    return restartReplies.isNotEmpty ? restartReplies.removeAt(0) : const HostActResult(ok: true, resumed: true);
  }

  @override
  HostKind? hostKind(String deviceId) => kind;
  @override
  String? hostBusy(String deviceId) => busy;

  @override
  bool get canPickAvatar => canPick;
  @override
  Future<Uint8List?> pickAvatar() async => picked;

  @override
  void callEveryHost(String call, {String? except}) => calls.add(call);
  @override
  String? get lastCall => null;
  @override
  bool get phoneForm => false;
  final noted = <String>[];
  @override
  void noteCall(String call) => noted.add(call);

  /// What was waited for under the wait card.
  final waited = <String>[];
  @override
  Future<T> waitFor<T>(String what, Future<T> Function() f, {String? detail}) {
    waited.add(what);
    return f();
  }
}

/// MODELS.md as host_get says it: rApp's draft, three rows, not confirmed.
Map<String, dynamic> modelsFixture({List<Map<String, dynamic>>? rows, List<Map<String, dynamic>> errors = const [], bool confirmed = false}) => {
      'file': 'MODELS.md',
      'rev': 'm1',
      'rows': rows ??
          [
            {'vendor': 'anthropic', 'model': 'claude-opus-5-6', 'effort': 'H', 'tier': 'strong'},
            {'vendor': 'anthropic', 'model': 'claude-sonnet-5-6', 'effort': 'H', 'tier': 'mid'},
            {'vendor': 'openai', 'model': 'gpt-6.2-sol', 'effort': 'H', 'tier': 'strong'},
          ],
      'uses': '- 写代码：强\n- 查资料：中',
      'confirmed': confirmed,
      'draft': !confirmed,
      'errors': errors,
    };

/// SOUL.md's levels as host_get says them: every trait, null when not set.
Map<String, dynamic> soulFixture(Map<String, int> set) =>
    {'file': 'SOUL.md', 'rev': 's1', 'levels': {for (final t in soulTraits) t.key: set[t.key]}};

Map<String, dynamic> profile() => {
      'name': 'Taichi Mori',
      'named': true,
      'since': '2026-12-04',
      'day': 7,
      'version': {'n': 2, 'since': '2026-12-07', 'note': '加了日报'},
      'ledger': true,
      'at': 1,
      'today': {'up_pct': 98, 'work_min': 414, 'fill': 0.64},
      'period': {'work_min': 1890, 'fee_usd': 25.8},
      'total': {'work_min': 2640},
      'recent': [
        for (var d = 14; d >= 1; d--) {'date': '2026-12-${d.toString().padLeft(2, '0')}', 'up_pct': 80 + d, 'work_min': 60},
      ],
    };

Future<void> show(WidgetTester tester, FakeLink link,
    {Size size = const Size(1194, 834), Widget? home, Map<String, dynamic> Function()? prof, TargetPlatform platform = TargetPlatform.iOS}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final profiles = HostProfiles((id, tag) async => (prof ?? profile)());
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(RappTheme.avatar, textSize: 15, platform: platform),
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

Widget opener({bool setUp = false}) => Builder(
      builder: (context) => Scaffold(
        body: TextButton(
            onPressed: () => setUp ? openHostSetUp(context, 'dev1') : openHostSettings(context, 'dev1'), child: const Text('open')),
      ),
    );

void main() {
  group('定时任务', () {
    Map<String, dynamic> jobs() => {
          'rev': 'c1',
          'jobs': [
            {
              'id': 'say',
              'enabled': true,
              'schedule': {'kind': 'every', 'every': '30m'},
              'payload': {'kind': 'agentTurn', 'message': '看看进度'},
              'createdBy': 'owner',
              'state': {'lastRunStatus': 'ok'},
            },
            {
              'id': 'backup',
              'name': '备份',
              'enabled': true,
              'schedule': {'kind': 'cron', 'expr': '0 3 * * *'},
              'payload': {
                'kind': 'command',
                'command': './backup.sh',
                'cwd': 'tools',
                'env': {'BASH_ENV': './x.sh'},
              },
              'createdBy': 'host',
              'approval': 'pending',
              'sig': 's1',
            },
            {
              'id': 'pull',
              'enabled': true,
              'schedule': {'kind': 'every', 'every': '1h'},
              'payload': {
                'kind': 'command',
                'argv': ['git', 'pull', 'a b'],
              },
              'createdBy': 'host',
              'approval': 'ok',
              'sig': 's2',
            },
          ],
        };

    testWidgets('the list: when, what, who and how it went; a Host command waits for 批准 or 不要', (tester) async {
      final link = FakeLink()..cron = jobs();
      await show(tester, link);
      expect(find.text('每 30 分钟'), findsOneWidget);
      expect(find.text('送话：看看进度'), findsOneWidget);
      expect(find.text('你加的 · 上次跑了'), findsOneWidget);
      expect(find.text('每天 03:00'), findsOneWidget);
      expect(find.text('Host 加的 · 还没跑过 · 等你批准'), findsOneWidget);
      expect(find.byKey(const Key('cron-approve-say')), findsNothing);
      // Everything that runs shows before 批准: where, with what.
      expect(find.text('在 tools 里跑'), findsOneWidget);
      expect(find.text('环境变量 BASH_ENV=./x.sh'), findsOneWidget);
      expect(find.text(cronScriptNote), findsOneWidget);
      expect(find.text("跑 git pull 'a b'"), findsOneWidget);
      await tester.tap(find.byKey(const Key('cron-approve-backup')));
      await tester.pumpAndSettle();
      expect(link.approved, ['backup@s1']);
      expect(find.byKey(const Key('cron-approve-backup')), findsNothing);
      expect(find.text('批准了，半分钟内开始按时跑'), findsOneWidget);
    });

    testWidgets('不要 stops it, as the owner\'s', (tester) async {
      final link = FakeLink()..cron = jobs();
      await show(tester, link);
      await tester.tap(find.byKey(const Key('cron-reject-backup')));
      await tester.pumpAndSettle();
      expect(link.cronAsks.single, {'act': 'reject', 'job': 'backup'});
      expect(tester.widget<Switch>(find.byKey(const Key('cron-switch-backup'))).value, isFalse);
      expect(find.byKey(const Key('host-changes')), findsNothing, reason: 'nothing left to write');
    });

    testWidgets('a switch and a new job are changes; 写入 puts the list at its revision', (tester) async {
      final link = FakeLink()..cron = jobs();
      await show(tester, link);
      await tester.tap(find.byKey(const Key('cron-switch-say')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('cron-add')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('cron-name')), 'Morning look');
      await tester.enterText(find.byKey(const Key('cron-time')), '9:05');
      await tester.enterText(find.byKey(const Key('cron-text')), '看看昨天的日志');
      await tester.tap(find.byKey(const Key('cron-save')));
      await tester.pumpAndSettle();
      expect(find.text('每天 09:05'), findsOneWidget);
      expect(find.text('改了 2 处'), findsOneWidget);
      await tester.tap(find.byKey(const Key('host-write')));
      await tester.pumpAndSettle();
      final put = link.cronAsks.single;
      expect((put['act'], put['rev']), ('put', 'c1'));
      final sent = [for (final j in put['jobs'] as List) j as Map];
      expect(sent.map((j) => j['id']), ['say', 'backup', 'pull', 'morning-look']);
      expect(sent[0]['enabled'], false);
      expect(sent[0].containsKey('state'), isFalse);
      expect(sent[3]['schedule'], {'kind': 'cron', 'expr': '5 9 * * *'});
      expect(sent[3]['payload'], {'kind': 'agentTurn', 'message': '看看昨天的日志'});
      expect(link.hostSets, isEmpty);
      expect(find.byKey(const Key('host-changes')), findsNothing);
    });

    testWidgets('editing a job: its form filled in; 删掉 takes it off', (tester) async {
      final link = FakeLink()..cron = jobs();
      await show(tester, link);
      await tester.tap(find.byKey(const Key('cron-row-say')));
      await tester.pumpAndSettle();
      expect(find.text('改定时任务'), findsOneWidget);
      expect(tester.widget<TextField>(find.byKey(const Key('cron-every'))).controller!.text, '30');
      expect(tester.widget<TextField>(find.byKey(const Key('cron-text'))).controller!.text, '看看进度');
      await tester.enterText(find.byKey(const Key('cron-every')), '0');
      await tester.tap(find.byKey(const Key('cron-save')));
      await tester.pump();
      expect(find.text('间隔要写一个大于 0 的数'), findsOneWidget);
      await tester.tap(find.byKey(const Key('cron-delete')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('cron-row-say')), findsNothing);
      expect(find.text('改了 1 处'), findsOneWidget);
    });

    testWidgets('a command changed here and not written: no 批准 until it is', (tester) async {
      final link = FakeLink()..cron = jobs();
      await show(tester, link);
      await tester.tap(find.byKey(const Key('cron-row-backup')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('cron-text')), 'make');
      await tester.tap(find.byKey(const Key('cron-save')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('cron-approve-backup')), findsNothing);
      expect(find.text(cronWriteFirstText), findsOneWidget);
      // Put back: what shows is what the device has, and 批准 is for it.
      await tester.tap(find.byKey(const Key('host-revert')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('cron-approve-backup')));
      await tester.pumpAndSettle();
      expect(link.approved, ['backup@s1']);
    });

    testWidgets('a new time for a command: what it runs stays as it was, argv and all', (tester) async {
      final link = FakeLink()..cron = jobs();
      await show(tester, link);
      await tester.tap(find.byKey(const Key('cron-row-pull')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('cron-every')), '2');
      await tester.tap(find.byKey(const Key('cron-save')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('host-write')));
      await tester.pumpAndSettle();
      final pull = (link.cronAsks.single['jobs'] as List).cast<Map>().firstWhere((j) => j['id'] == 'pull');
      expect(pull['payload'], {'kind': 'command', 'argv': ['git', 'pull', 'a b']});
      expect(pull['schedule'], {'kind': 'every', 'every': '2h'});
      expect(link.approved, isEmpty, reason: 'a change is not a 批准');
    });

    testWidgets('an older service: its 定时送话 greyed, and why', (tester) async {
      final link = FakeLink()..cron = null;
      await show(tester, link);
      expect(find.text(hostCronOldText), findsOneWidget);
      expect(find.text('送话：看看进度'), findsOneWidget);
      expect(find.byKey(const Key('cron-add')), findsNothing);
      expectFits(tester, 'old 定时任务');
    });

    test('an id from the name, else from the time; never one taken', () {
      expect(cronIdFor('Morning look!', {}), 'morning-look');
      expect(cronIdFor('看日志', {}, now: DateTime.fromMillisecondsSinceEpoch(0xabc)), 'job-abc');
      expect(cronIdFor('a', {'a', 'a-2'}), 'a-3');
    });
  });

  testWidgets('landscape_fits_without_scroll', (tester) async {
    await show(tester, FakeLink());
    expect([for (final w in tester.widgetList<InkWell>(find.byWidgetPredicate((w) => w is InkWell && '${w.key}'.contains('host-tab-')))) '${w.key}'],
        ["[<'host-tab-档案'>]", "[<'host-tab-灵魂矩阵'>]", "[<'host-tab-模型'>]", "[<'host-tab-巡检'>]", "[<'host-tab-岗位'>]"]);
    // Lands on 巡检.
    expect(find.text('巡检频率'), findsOneWidget);
    expectFits(tester, '巡检');
    await tester.tap(tab('档案'));
    await tester.pump();
    expect(find.text('这一期工时'), findsOneWidget);
    expect(tester.getTopLeft(find.text('工作量')).dx, greaterThan(tester.getTopLeft(find.text('身份')).dx + 300));
    expectFits(tester, '档案');
    await tester.tap(tab('岗位'));
    await tester.pump();
    expect(find.text('Host 目录'), findsOneWidget);
    expectFits(tester, '岗位');
  });

  for (final (what, size) in const [('Mac 1000', Size(1000, 800)), ('Mac 1280', Size(1280, 800))]) {
    testWidgets('$what: all five tabs fit without overflow, 档案 is two columns on one screen', (tester) async {
      await show(tester, FakeLink(), size: size, platform: TargetPlatform.macOS);
      expect(tab('档案'), findsOneWidget);
      expect(find.text('巡检频率'), findsOneWidget, reason: 'wide lands on 巡检');
      expectFits(tester, '$what 巡检');
      await tester.tap(tab('档案'));
      await tester.pump();
      expectFits(tester, '$what 档案');
      expect(tester.getTopLeft(find.text('工作量')).dx, greaterThan(tester.getTopLeft(find.text('身份')).dx + 300));
      // Even with 「改了 1 处」 and 「还原」 beside the tabs, all five tabs stay unclipped and unscrollable.
      await tester.tap(tab('巡检'));
      await tester.pump();
      await tester.tap(find.byKey(const Key('host-report-daily')));
      await tester.pump();
      expect(find.text('改了 1 处'), findsOneWidget);
      expectFits(tester, '$what dirty');
    });
  }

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

  group('soul matrix in landscape (SF-261213-09)', () {
    Future<void> soul(WidgetTester tester, Size size, FakeViewPadding safe, TargetPlatform platform) async {
      tester.view.padding = safe;
      await show(tester, FakeLink(), size: size, platform: platform);
      await tester.tap(tab(soulTab));
      await tester.pump();
      expect(tester.takeException(), isNull);
    }

    Rect rectOf(WidgetTester tester, Key k) => tester.getRect(find.byKey(k));
    List<Key> sliderKeys(WidgetTester tester) => [for (final s in tester.widgetList<StepSlider>(find.byType(StepSlider))) s.key!];

    /// One column on the left, every slider at one x and 48 high, the groups in their order top to bottom; the radar
    /// right of all of them.
    void expectOneColumn(WidgetTester tester, String what) {
      final keys = sliderKeys(tester);
      expect(keys, hasLength(12), reason: what);
      expect(keys, [for (final g in soulGroups) for (final s in g.traits) Key('soul-${s.key}')], reason: what);
      final rects = [for (final k in keys) rectOf(tester, k)];
      for (final r in rects) {
        expect(r.left, rects.first.left, reason: '$what: every slider at one x');
        expect(r.height, 48, reason: '$what: rows not squeezed');
      }
      for (var i = 1; i < rects.length; i++) {
        expect(rects[i].top, greaterThanOrEqualTo(rects[i - 1].bottom), reason: '$what: one under the other');
      }
      final radar = rectOf(tester, const Key('soul-radar'));
      expect(radar.left, greaterThanOrEqualTo(rects.map((r) => r.right).reduce((a, b) => a > b ? a : b)), reason: '$what: radar on the right');
    }

    for (final (what, size, safe, platform) in const [
      ('iPad landscape', Size(1194, 834), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('Mac 1280', Size(1280, 800), FakeViewPadding(), TargetPlatform.macOS),
      ('Mac 1700', Size(1700, 1000), FakeViewPadding(), TargetPlatform.macOS),
    ]) {
      testWidgets('$what: the sliders one column on the left, the radar on the right', (tester) async {
        await soul(tester, size, safe, platform);
        expectOneColumn(tester, what);
      });
    }

    for (final (what, size, safe, platform) in const [
      ('iPad mini landscape', Size(1133, 744), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('Duo unfolded landscape', Size(951, 669), FakeViewPadding(bottom: 34), TargetPlatform.android),
      ('Duo unfolded, side insets', Size(951, 669), FakeViewPadding(right: 84, bottom: 34), TargetPlatform.android),
    ]) {
      testWidgets('$what: the left scrolls to the last slider, rows 48, the radar stays put', (tester) async {
        await soul(tester, size, safe, platform);
        expectOneColumn(tester, what);
        final scroll = find.descendant(of: find.byKey(const Key('soul-scroll')), matching: find.byType(Scrollable)).first;
        final pos = tester.state<ScrollableState>(scroll).position;
        expect(pos.maxScrollExtent, greaterThan(0), reason: 'too low for 12 rows of 48: it scrolls');
        // Nothing else on the tab scrolls: the radar is not in a scroll view.
        expect(find.ancestor(of: find.byKey(const Key('soul-radar')), matching: find.byType(Scrollable)), findsNothing);
        final radar = rectOf(tester, const Key('soul-radar'));
        final last = Key('soul-${soulGroups.last.traits.last.key}');
        await tester.drag(find.byKey(const Key('soul-scroll')), const Offset(0, -2000));
        await tester.pumpAndSettle();
        expect(pos.pixels, pos.maxScrollExtent);
        final view = tester.getRect(find.byKey(const Key('soul-scroll')));
        final r = rectOf(tester, last);
        expect(r.bottom, lessThanOrEqualTo(view.bottom), reason: 'the last slider shows whole');
        expect(r.top, greaterThanOrEqualTo(view.top));
        expect(r.height, 48);
        expect(rectOf(tester, const Key('soul-radar')), radar, reason: 'the radar did not move');
        expectOneColumn(tester, '$what, scrolled');
        expect(tester.takeException(), isNull);
        // And the last one can be set from there.
        final track = find.descendant(of: find.byKey(last), matching: find.byKey(const Key('step-track')));
        await tester.tapAt(tester.getRect(track).centerRight - const Offset(2, 0));
        await tester.pump();
        expect(tester.widget<FilledButton>(find.byKey(const Key('host-write'))).onPressed, isNotNull);
      });
    }
  });

  group('the band and phone widths (SF-261213-13)', () {
    const twoColumns = [
      ('Duo landscape 951x669', Size(951, 669), FakeViewPadding(bottom: 34), TargetPlatform.android),
      ('iPad landscape 1194x834', Size(1194, 834), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('Mac 1280x800', Size(1280, 800), FakeViewPadding(), TargetPlatform.macOS),
      ('Mac 1700x1000', Size(1700, 1000), FakeViewPadding(), TargetPlatform.macOS),
    ];
    const upright = [
      ('iPad portrait 834x1194', Size(834, 1194), FakeViewPadding(top: 32, bottom: 20), TargetPlatform.iOS),
      ('phone 390x844', Size(390, 844), FakeViewPadding(top: 47, bottom: 34), TargetPlatform.iOS),
    ];

    Future<void> at(WidgetTester tester, Size size, FakeViewPadding safe, TargetPlatform platform) async {
      tester.view.padding = safe;
      tester.view.viewPadding = safe;
      await show(tester, FakeLink(), size: size, platform: platform);
      expect(tester.takeException(), isNull);
    }

    /// The single lines on screen whose text is wider than their box.
    List<String> cut(WidgetTester tester) => [
          for (final e in find.byType(RichText).evaluate())
            if (e.renderObject case final RenderParagraph p when p.hasSize && (p.maxLines == 1 || !p.softWrap))
              if ((TextPainter(text: p.text, textDirection: TextDirection.ltr, textScaler: p.textScaler)..layout()).width > p.size.width + .5)
                p.text.toPlainText(),
        ];

    for (final (what, size, safe, platform) in twoColumns) {
      testWidgets('$what: the numbers\' labels 8 or more apart, an English tag whole or not there', (tester) async {
        await at(tester, size, safe, platform);
        const tags = ['DAY', 'WORK', 'LOAD', 'ASK'];
        final rects = [for (final x in tags) tester.getRect(find.byKey(Key('host-vital-$x')))];
        for (var i = 1; i < rects.length; i++) {
          expect(rects[i - 1].overlaps(rects[i]), isFalse, reason: '$what: ${tags[i - 1]} and ${tags[i]}');
          expect(rects[i].left - rects[i - 1].right, greaterThanOrEqualTo(8), reason: '$what: ${tags[i - 1]} to ${tags[i]}');
        }
        for (final (i, x) in tags.indexed) {
          final label = find.byKey(Key('host-vital-$x'));
          for (final name in ['入职', '今天工时', '用满率', '待定']) {
            final f = find.descendant(of: label, matching: find.text(name));
            if (f.evaluate().isEmpty) continue;
            expect(tester.getRect(f).width, greaterThanOrEqualTo(tester.getSize(find.text(name)).width), reason: '$what: $name whole');
          }
          final tag = find.descendant(of: label, matching: find.text(x));
          if (tag.evaluate().isNotEmpty) expect(tester.getRect(tag).right, lessThanOrEqualTo(rects[i].right + .5), reason: '$what: $x whole');
        }
        expect(cut(tester).where((s) => tags.contains(s) || ['入职', '今天工时', '用满率', '待定'].contains(s)), isEmpty, reason: '$what: no label cut');
      });
    }

    for (final (what, size, safe, platform) in [...twoColumns, ...upright]) {
      testWidgets('$what: every letter of the ring\'s tag outside the ticks, the avatar inside them', (tester) async {
        await at(tester, size, safe, platform);
        final ring = find.byKey(const Key('host-ring'));
        final painter = tester.widget<CustomPaint>(ring).painter! as HostRingPainter;
        final box = tester.getSize(ring);
        final g = painter.geometry(box);
        final o = box.center(Offset.zero);
        // The ticks reach to outer, and their round caps half a stroke past it.
        final ticks = g.outer + HostRingPainter.stroke / 2;
        expect(g.glyphs, hasLength('HOST ID dev1'.length));
        double distance(Offset p, Offset a, Offset b) {
          final ab = b - a;
          final t = (((p - a).dx * ab.dx + (p - a).dy * ab.dy) / (ab.dx * ab.dx + ab.dy * ab.dy)).clamp(0.0, 1.0);
          return (p - (a + ab * t)).distance;
        }

        for (final (i, x) in g.glyphs.indexed) {
          final c = math.cos(x.angle), s = math.sin(x.angle);
          Offset turn(double dx, double dy) => x.center + Offset(dx * c - dy * s, dx * s + dy * c);
          final w = x.size.width / 2, h = x.size.height / 2;
          final corners = [turn(-w, -h), turn(w, -h), turn(w, h), turn(-w, h)];
          final nearest = [for (var k = 0; k < 4; k++) distance(o, corners[k], corners[(k + 1) % 4])].reduce(math.min);
          expect(nearest, greaterThan(ticks), reason: '$what: letter $i clear of the ticks');
          for (final p in corners) {
            expect((p - o).distance, lessThanOrEqualTo(box.width / 2 + 1), reason: '$what: letter $i in the ring\'s box');
          }
        }
        final avatar = tester.getSize(find.descendant(of: ring, matching: find.byType(HostAvatar)));
        expect(avatar.width / 2, lessThanOrEqualTo(g.inner - HostRingPainter.stroke / 2), reason: '$what: the avatar inside the ticks');
      });
    }

  });

  group('pad landscape (SF-261212-14/15)', () {
    /// The page on a pad [size], with its safe area.
    Future<void> pad(WidgetTester tester, Size size, FakeViewPadding safe) async {
      tester.view.padding = safe;
      await show(tester, FakeLink(), size: size);
    }

    double x(WidgetTester tester, String s) => tester.getTopLeft(find.text(s).first).dx;

    for (final (what, size, safe) in const [
      ('Duo unfolded', Size(951, 669), FakeViewPadding(bottom: 34)),
      ('Duo unfolded, side insets', Size(951, 669), FakeViewPadding(right: 84, bottom: 34)),
      ('iPad mini', Size(1133, 744), FakeViewPadding(top: 32, bottom: 20)),
      ('iPad A16', Size(1180, 820), FakeViewPadding(top: 32, bottom: 20)),
      ('iPad Pro 11', Size(1210, 834), FakeViewPadding(top: 32, bottom: 20)),
    ]) {
      testWidgets('$what: every tab in two columns on one screen', (tester) async {
        await pad(tester, size, safe);
        expect(tab('档案'), findsOneWidget);
        // The band is one row: the numbers beside the name, not under it.
        expect(tester.getCenter(find.text('今天工时')).dy - tester.getCenter(find.byKey(const Key('host-name'))).dy, lessThan(40));
        expect(find.textContaining('14 天在岗'), findsOneWidget);
        expectFits(tester, '巡检');
        expect(x(tester, '定时任务'), greaterThan(x(tester, '巡检回路') + 300));
        await tester.tap(tab('岗位'));
        await tester.pump();
        expectFits(tester, '岗位');
        expect(x(tester, '盯着的文件'), greaterThan(x(tester, 'Host 目录') + 300));
        await tester.tap(tab('档案'));
        await tester.pump();
        expectFits(tester, '档案');
        expect(x(tester, '工作量'), greaterThan(x(tester, '身份') + 300));
        await tester.tap(tab(modelsTab));
        await tester.pump();
        expect(tester.takeException(), isNull, reason: modelsTab);
        // 模型 is not in two columns (SF-261213-03): the matrix across the page, 「哪类活用哪一档」 under it, on one screen.
        expectFits(tester, modelsTab);
        expect(tester.getTopLeft(find.text('USES')).dy, greaterThan(tester.getBottomLeft(find.byKey(const Key('models-matrix'))).dy));
        expect((tester.getRect(find.byKey(const Key('models-matrix'))).right - tester.getRect(find.byKey(const Key('models-add'))).right).abs(), lessThan(1));
        await tester.tap(tab(soulTab));
        await tester.pump();
        expect(tester.takeException(), isNull, reason: soulTab);
        // The sliders in one column on the left, the radar on the right (SF-261213-09; the rest in its own group).
        expect(find.byType(StepSlider), findsNWidgets(12));
        final radar = tester.getRect(find.byKey(const Key('soul-radar')));
        for (final g in soulGroups) {
          expect(tester.getRect(find.byKey(Key('soul-group-${g.name}'))).right, lessThanOrEqualTo(radar.left));
        }
      });
    }

    for (final (what, size) in const [('iPad', Size(834, 1194)), ('Duo', Size(669, 951))]) {
      testWidgets('$what portrait stays one column', (tester) async {
        await show(tester, FakeLink(), size: size);
        expect(tab('档案'), findsOneWidget);
        expect(x(tester, '工作量'), x(tester, '身份'));
        await tester.tap(tab('巡检'));
        await tester.pump();
        expect(x(tester, '定时任务'), x(tester, '巡检回路'));
      });
    }

    testWidgets('a small landscape tablet (under 900) stays one column', (tester) async {
      await show(tester, FakeLink(), size: const Size(800, 600));
      expect(x(tester, '工作量'), x(tester, '身份'));
    });

    testWidgets('a narrow landscape Mac window stays one column', (tester) async {
      await show(tester, FakeLink(), size: const Size(951, 669), platform: TargetPlatform.macOS);
      expect(x(tester, '工作量'), x(tester, '身份'));
    });
  });

  testWidgets('the band: name, version, chips and numbers', (tester) async {
    await show(tester, FakeLink());
    expect(find.text('Taichi Mori'), findsOneWidget);
    expect(find.text('第 2 版 · 加了日报 · mini'), findsOneWidget);
    expect(find.text('● 在岗'), findsOneWidget);
    expect(find.text('叫你 峻哥'), findsOneWidget);
    expect(find.text('7'), findsOneWidget);
    expect(find.text('6.9'), findsOneWidget);
    // 用满率: a ratio, in 倍.
    expect(find.text('0.6'), findsOneWidget);
    expect(find.text('倍'), findsOneWidget);
    expect(find.text('64'), findsNothing);
    // No round and no asks known: dashes.
    expect(find.text('上一轮巡检 — · 下一轮 —'), findsOneWidget);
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

  testWidgets('no config and the component off: 上岗 puts the Host to work and the page reads it again', (tester) async {
    final link = FakeLink(comps: FakeComps(on: false))..config = null;
    await show(tester, link);
    expect(find.text(hostNoneText), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-onboard')));
    await tester.pumpAndSettle();
    expect(find.byType(HostOnboard), findsOneWidget);
    await tester.tap(find.byKey(const Key('onboard-next')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('onboard-next')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(link.inits.single['dir'], '/Users/x/rapp/agent/dev1');
    expect(find.byType(HostOnboard), findsNothing);
    expect(find.text(hostNoneText), findsNothing);
    expect(find.text(onboardDoneText), findsOneWidget);
  });

  testWidgets('a device without a Host: opening its settings starts 上岗, then lands on the settings', (tester) async {
    final link = FakeLink(comps: FakeComps(on: false))..config = null;
    await show(tester, link, home: opener());
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    expect(find.byType(HostOnboard), findsOneWidget);
    expect(find.byType(HostSettingsPage), findsNothing);
    // Closed: nothing opens.
    await tester.tap(find.byKey(const Key('onboard-close')));
    await tester.pumpAndSettle();
    expect(find.byType(HostSettingsPage), findsNothing);
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    for (final k in ['onboard-next', 'onboard-next', 'onboard-go']) {
      await tester.tap(find.byKey(Key(k)));
      await tester.pumpAndSettle();
    }
    expect(find.byType(HostSettingsPage), findsOneWidget);
    expect(find.text(onboardDoneText), findsOneWidget);
  });

  testWidgets('a device with a Host: its settings open at once', (tester) async {
    final link = FakeLink(comps: FakeComps(on: false));
    await show(tester, link, home: opener());
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    expect(find.byType(HostOnboard), findsNothing);
    expect(find.byType(HostSettingsPage), findsOneWidget);
  });

  test('host_init from the hub has no ok: the steps say it', () {
    expect(hostInitOk({'ok': true, 'steps': []}), isTrue);
    expect(hostInitOk({'ok': false, 'steps': []}), isFalse);
    expect(hostInitOk({'steps': [{'step': 'dir', 'ok': true}, {'step': 'component', 'ok': true}]}), isTrue);
    expect(hostInitOk({'steps': [{'step': 'dir', 'ok': true}, {'step': 'skills', 'ok': false}]}), isFalse);
    expect(hostInitOk({'steps': []}), isFalse);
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
    // Kept as the last call given, for the next 上岗.
    expect(link.noted, ['老板']);
  });

  testWidgets('a call not written is not kept', (tester) async {
    final link = FakeLink();
    await show(tester, link, size: const Size(834, 1194));
    await tester.tap(find.byKey(const Key('host-row-call')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('host-call-field')), '老板');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(link.noted, isEmpty);
  });

  testWidgets('a device whose Host component is on: the page opens at once and reads there', (tester) async {
    final link = FakeLink()..gate = Completer<void>();
    await show(tester, link, home: opener());
    await tester.tap(find.text('open'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(HostSettingsPage), findsOneWidget);
    expect(link.waited, isEmpty);
    link.gate!.complete();
    await tester.pumpAndSettle();
  });

  testWidgets('while it is not known whether there is a Host: the wait card, and a second tap opens nothing more',
      (tester) async {
    final link = FakeLink(comps: FakeComps(on: false))
      ..config = null
      ..gate = Completer<void>();
    await show(tester, link, home: opener());
    await tester.tap(find.text('open'));
    await tester.pump();
    await tester.tap(find.text('open'));
    await tester.pump();
    expect(link.waited, ['正在打开 Host 设置…']);
    expect(find.byType(HostOnboard), findsNothing);
    link.gate!.complete();
    await tester.pumpAndSettle();
    expect(find.byType(HostOnboard), findsOneWidget);
    // Once decided, a tap asks again.
    await tester.tap(find.byKey(const Key('onboard-close')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    expect(link.waited, hasLength(2));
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

  // SF-261213-31 ②: Codex and OpenCode cannot keep the Host out of rApp's data (its approvals among it): the page says so.
  testWidgets('Codex says that approving cannot keep the Host out; Claude Code does not', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    await tester.tap(tab('岗位'));
    await tester.pump();
    expect(find.byKey(const Key('host-tool-unguarded')), findsNothing, reason: 'Claude Code, with its sandbox');
    await tester.tap(find.byKey(const Key('host-row-tool')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Codex').last);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('host-tool-unguarded')), findsOneWidget);
    expect(find.textContaining('批准拦不住它'), findsOneWidget);
  });

  testWidgets('其他…: a program the user names, its skills into AGENTS.md', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    await tester.tap(tab('岗位'));
    await tester.pump();
    expect(find.byKey(const Key('host-tool-agents')), findsNothing);
    Future<void> other(String name) async {
      await tester.tap(find.byKey(const Key('host-row-tool')));
      await tester.pumpAndSettle();
      expect(find.text('OpenCode'), findsNothing, reason: 'not found on the device');
      await tester.tap(find.byKey(const Key('host-tool-other')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('host-ask-field')), name);
      await tester.tap(find.text('确定'));
      await tester.pumpAndSettle();
    }

    await other('a;b');
    expect(find.text(hostProgramText), findsOneWidget);
    expect(find.text('claude'), findsOneWidget, reason: 'the start command is left as it was');
    await other(' gemini ');
    expect(find.text('gemini'), findsNWidgets(2), reason: 'the tool and the start command');
    expect(find.text(hostAgentsMdText), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.comps.sets.single?['start'], ['gemini']);
    expect(link.hostSets.single['install'], 'gemini');
  });

  testWidgets('a device from before the table: no 其他…, nothing half written', (tester) async {
    final link = FakeLink()..noTable = true;
    await show(tester, link);
    await tester.tap(tab('岗位'));
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-row-tool')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('host-tool-other')), findsNothing);
    expect(find.text('codex'), findsWidgets, reason: 'its programs by their names');
    await tester.tap(find.byKey(const Key('host-tool-codex')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.hostSets.single['install'], 'codex');
  });

  testWidgets('degraded component shows its reason and fix on the page', (tester) async {
    final link = FakeLink();
    link.comps
      ..status = 'degraded'
      ..reason = '启动的程序被设成什么都不问你就做，改回来再开'
      ..fix = '~/.gemini/antigravity-cli/settings.json 里的 toolPermission 不要用 always-proceed';
    await show(tester, link);
    expect(find.byKey(const Key('host-status-problem')), findsOneWidget);
    expect(find.text('启动的程序被设成什么都不问你就做，改回来再开'), findsOneWidget);
    expect(find.text('~/.gemini/antigravity-cli/settings.json 里的 toolPermission 不要用 always-proceed'), findsOneWidget);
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
    expect(link.comps.sets.first?['dir'], '/Users/x/rapp/agent/new/');
    // What the user had set comes back over what putting the Host to work wrote.
    expect(link.comps.config['name'], 'host');
    expect(link.comps.config['start'], ['claude']);
    expect(link.inits.single, {'dir': '/Users/x/rapp/agent/new/', 'harness': 'claude', 'name': 'Taichi Mori', 'since': '2026-12-04', 'call': '峻哥'});
    // The profile as it is goes into the new file whole.
    expect(link.hostSets.single, {'rev': 'r1', 'set': {'profile': {'name': 'Taichi Mori', 'since': '2026-12-04', 'call': '峻哥'}}});
    expect(find.byKey(const Key('host-changes')), findsNothing);
  });

  testWidgets('moving the Host keeps the start command, patrol, terminal name and switch written with it', (tester) async {
    // The component is off: moving the Host does not turn it on.
    final link = FakeLink(comps: FakeComps(on: false));
    await show(tester, link);
    await tester.tap(find.byKey(const Key('host-patrol')));
    await tester.pump();
    await tester.tap(tab('岗位'));
    await tester.pump();
    Future<void> type(String row, String text) async {
      await tester.tap(find.byKey(Key('host-row-$row')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('host-ask-field')), text);
      await tester.tap(find.text('确定'));
      await tester.pumpAndSettle();
    }

    await type('dir', '/Users/x/rapp/agent/new');
    await type('start', 'claude --verbose');
    expect(find.text('改了 3 处'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    for (var i = 0; i < 6; i++) {
      await tester.pump();
    }
    expect(link.inits.single['harness'], 'claude');
    expect(link.comps.config, {
      'dir': '/Users/x/rapp/agent/new',
      'start': ['claude', '--verbose'],
      'name': 'host',
      'patrol': false,
      'say': {'every_minutes': 30, 'text': '看看进度'},
    });
    expect(link.comps.on, isFalse);
    expect(find.byKey(const Key('host-changes')), findsNothing);
    expect(find.text('已生效'), findsOneWidget);
  });

  testWidgets('host-rename-fix: the terminal name is read only, and says it follows the name', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    await tester.tap(tab('岗位'));
    await tester.pump();
    expect(tester.widget<Text>(find.byKey(const Key('host-row-term-name-value'))).data, 'host');
    expect(find.text('跟着「档案」里的名字走'), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('host-row-term-name')), matching: find.byIcon(Icons.chevron_right)), findsNothing);
    await tester.tap(find.byKey(const Key('host-row-term-name')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('host-ask-field')), findsNothing, reason: 'nothing to edit');
    expect(find.byKey(const Key('host-changes')), findsNothing);
    expect(link.comps.sets, isEmpty);
  });

  testWidgets('the last and next round, and the open asks in the warning colour', (tester) async {
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final link = FakeLink()..extra = {'round': {'at': 'x', 'epoch': now - 7 * 60 - 10}, 'ask_open': 3, 'ask_file': '等你定.md'};
    await show(tester, link);
    expect(find.text('上一轮巡检 7 分钟前 · 下一轮 8 分钟后'), findsOneWidget);
    final ask = tester.widget<Text>(find.text('3'));
    final t = RappTokens.of(tester.element(find.text('3')));
    expect(ask.style?.color, t.warn);
    expect(find.text('你答了 等你定.md 里的事'), findsOneWidget);
    // None open: the number in the usual colour.
    link.extra = {'round': {'at': 'x', 'epoch': now - 20 * 60}, 'ask_open': 0};
    await tester.pumpWidget(const SizedBox());
    await show(tester, link);
    expect(find.text('上一轮巡检 20 分钟前 · 下一轮马上'), findsOneWidget);
    expect(tester.widget<Text>(find.text('0')).style?.color, isNot(RappTokens.of(tester.element(find.text('0'))).warn));
  });

  testWidgets('a new avatar is a change and goes with host_set', (tester) async {
    final png = Uint8List.fromList([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 7]);
    final link = FakeLink()..picked = png;
    await show(tester, link, size: const Size(834, 1194));
    await tester.tap(find.byKey(const Key('host-row-name')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-edit-avatar')));
    await tester.pumpAndSettle();
    expect(find.text('改了 1 处'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.hostSets.single, {'rev': 'r1', 'avatar': base64Encode(png)});
  });

  testWidgets('no picker here: the name row edits the name only', (tester) async {
    final link = FakeLink()..canPick = false;
    await show(tester, link, size: const Size(834, 1194));
    await tester.tap(find.byKey(const Key('host-row-name')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('host-edit-avatar')), findsNothing);
    expect(find.byKey(const Key('host-ask-field')), findsOneWidget);
  });

  testWidgets('name-line: a name pasted with a line break in it is saved with a space', (tester) async {
    final link = FakeLink()..canPick = false;
    await show(tester, link, size: const Size(834, 1194));
    await tester.tap(find.byKey(const Key('host-row-name')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('host-ask-field')), ' 小三\u{2028}xi 小加\u{2029}');
    expect(tester.widget<TextField>(find.byKey(const Key('host-ask-field'))).controller!.text, ' 小三 xi 小加 ', reason: 'the box keeps it on one line');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect((link.hostSets.single['set']['profile'] as Map)['name'], '小三 xi 小加');
  });

  testWidgets('它叫你 for every Host: a Host not told is owed in the prefs, and told when its device is back', (tester) async {
    // A phone or tablet: every device is asked through the hub.
    final prev = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = prev);
    final tmp = Directory.systemTemp.createTempSync('host_settings_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final data = DataDir(tmp.path);
    Directory(data.localDir).createSync(recursive: true);
    File('${data.localDir}/service.json').writeAsStringSync('{"id": "me"}');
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
        {'id': 'm3', 'name': 'studio'},
      ],
    });
    t.emit({'event': 'components', 'id': 'm1', 'components': [{'id': 'host', 'name': 'Host', 'on': true, 'status': 'running'}]});
    t.emit({'event': 'components', 'id': 'm2', 'components': [{'id': 'host', 'name': 'Host', 'on': false, 'status': 'off'}]});
    Future<void> flush() => Future<void>.delayed(const Duration(milliseconds: 20));
    await tester.runAsync(flush);
    // m3's Host was seen in an earlier run; m3 is offline now (no list), m2's Host is off now.
    final s = MainState(hub: hub, data: data, prefs: UiPrefs(hostDevices: {'m2', 'm3'}));
    expect(s.hostDevices(), ['m1']);
    s.callEveryHost('老板', except: 'dev1');
    await tester.runAsync(flush);
    expect(asked.map((c) => c['id']).toSet(), {'m1', 'm3'});
    expect(s.owedCalls, {'m1': '老板', 'm3': '老板'});
    // Kept across runs.
    final saved = UiPrefs.load(data.prefsDir()!);
    expect(saved.owedCalls, {'m1': '老板', 'm3': '老板'});
    expect(saved.hostDevices, {'m1', 'm3'});
    // The next run: back online, told, no longer owed.
    s.dispose();
    final again = MainState(hub: hub, data: data, prefs: saved);
    addTearDown(again.dispose);
    fail = false;
    asked.clear();
    t.emit({'event': 'presence', 'id': 'm3', 'online': true});
    await tester.runAsync(flush);
    expect(asked.map((c) => (c['id'], c['call'])), [('m3', '老板')]);
    expect(again.owedCalls, {'m1': '老板'});
    expect(UiPrefs.load(data.prefsDir()!).owedCalls, {'m1': '老板'});
  });

  testWidgets('a picked picture becomes a small PNG', (tester) async {
    final out = await tester.runAsync(() async {
      final rec = ui.PictureRecorder();
      Canvas(rec).drawRect(const Rect.fromLTWH(0, 0, 600, 300), Paint()..color = const Color(0xff3366cc));
      final img = await rec.endRecording().toImage(600, 300);
      final raw = (await img.toByteData(format: ui.ImageByteFormat.png))!.buffer.asUint8List();
      final small = await avatarBytes(raw);
      final back = (await (await ui.instantiateImageCodec(small)).getNextFrame()).image;
      return (small, back.width, back.height);
    });
    final (small, w, h) = out!;
    expect(small.sublist(0, 4), [0x89, 0x50, 0x4e, 0x47]);
    expect((w, h), (avatarSide, avatarSide ~/ 2));
    final threw = await tester.runAsync(() async {
      try {
        await avatarBytes(Uint8List.fromList([1, 2, 3]));
        return false;
      } catch (_) {
        return true;
      }
    });
    expect(threw, isTrue);
  });

  testWidgets('the last call: the one set, else one still owed; the link reads the phone form', (tester) async {
    final tmp = Directory.systemTemp.createTempSync('host_call_state');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final data = DataDir(tmp.path);
    Directory(data.localDir).createSync(recursive: true);
    File('${data.localDir}/service.json').writeAsStringSync('{"id": "me"}');
    final hub = HubClient(FakeTransport());
    final s = MainState(hub: hub, data: data, prefs: UiPrefs(owedCalls: {'m1': '老板'}));
    addTearDown(s.dispose);
    final link = MainStateHostLink(s);
    expect(link.lastCall, '老板');
    link.noteCall('峻哥');
    expect(link.lastCall, '峻哥');
    expect(link.phoneForm, s.phoneForm);
    // Kept for the next run.
    final again = MainState(hub: hub, data: data, prefs: UiPrefs());
    addTearDown(again.dispose);
    expect(MainStateHostLink(again).lastCall, '峻哥');
  });

  test('owed calls and known Hosts survive the prefs file', () {
    final tmp = Directory.systemTemp.createTempSync('host_prefs_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    UiPrefs(owedCalls: {'a': '峻哥'}, hostDevices: {'a', 'b'}).save(tmp.path);
    final p = UiPrefs.load(tmp.path);
    expect(p.owedCalls, {'a': '峻哥'});
    expect(p.hostDevices, {'a', 'b'});
    expect(UiPrefs().owedCalls, isEmpty);
    expect(UiPrefs().hostDevices, isEmpty);
  });

  testWidgets('设置 Host › (需要你, the phone card): 上岗, then the settings saying the Host is starting', (tester) async {
    final link = FakeLink(comps: FakeComps(on: false))..config = null;
    await show(tester, link, home: opener(setUp: true));
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    expect(find.byType(HostOnboard), findsOneWidget);
    // Closed before the Host is at work: nothing more opens.
    await tester.tap(find.byKey(const Key('onboard-close')));
    await tester.pumpAndSettle();
    expect(find.byType(HostSettingsPage), findsNothing);
    await tester.tap(find.text('open'));
    await tester.pumpAndSettle();
    for (final k in ['onboard-next', 'onboard-next', 'onboard-go']) {
      await tester.tap(find.byKey(Key(k)));
      await tester.pumpAndSettle();
    }
    expect(link.inits, hasLength(1));
    expect(find.byType(HostSettingsPage), findsOneWidget);
    expect(find.text(onboardDoneText), findsOneWidget);
  });

  testWidgets('landscape: 档案 tab edits identity and shows read-only workload; band has no duplicate triggers', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    // No duplicate identity dialog or standalone profile page triggers on the band.
    await tester.tap(find.byKey(const Key('host-name')));
    await tester.pumpAndSettle();
    expect(find.byType(Dialog), findsNothing);
    await tester.tap(find.byKey(const Key('host-ring')));
    await tester.pumpAndSettle();
    expect(find.byType(Dialog), findsNothing);
    await tester.tap(find.text('今天工时'));
    await tester.pumpAndSettle();
    expect(find.byType(HostSettingsPage), findsOneWidget);
    // Switch to 档案 tab to edit identity and view workload in two columns.
    await tester.tap(tab('档案'));
    await tester.pump();
    expect(tester.getTopLeft(find.text('工作量')).dx, greaterThan(tester.getTopLeft(find.text('身份')).dx + 300));
    for (final row in ['name', 'call', 'since', 'version']) {
      expect(find.byKey(Key('host-row-$row')), findsOneWidget, reason: row);
    }
    for (final row in ['period-work', 'period-fee', 'total-work']) {
      expect(tester.widget<InkWell>(find.byKey(Key('host-row-$row'))).onTap, isNull, reason: '$row is read-only');
    }
    expect(find.byKey(const Key('host-version-up')), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-row-call')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('host-call-field')), '老板');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(find.text('老板'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-version-up')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('host-ask-field')), '加了周报');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(find.text('改了 2 处'), findsOneWidget);
    expect(find.text('叫你 老板'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    final p = link.hostSets.single['set']['profile'] as Map;
    expect(p['call'], '老板');
    expect((p['versions'] as List).last['note'], '加了周报');
  });

  testWidgets('它叫你 confirmed unchanged: no other Host is told on the next 写入', (tester) async {
    final link = FakeLink();
    await show(tester, link, size: const Size(834, 1194));
    await tester.tap(find.byKey(const Key('host-row-call')));
    await tester.pumpAndSettle();
    expect(tester.widget<Checkbox>(find.byKey(const Key('host-call-all'))).value, isTrue);
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('host-changes')), findsNothing);
    await tester.tap(tab('巡检'));
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-report-daily')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.hostSets, hasLength(1));
    expect(link.calls, isEmpty);
  });

  testWidgets('moving the Host carries the whole profile: versions, every key, and the picture', (tester) async {
    final png = await tester.runAsync(() async {
      final rec = ui.PictureRecorder();
      Canvas(rec).drawRect(const Rect.fromLTWH(0, 0, 4, 4), Paint()..color = const Color(0xff00ff00));
      final img = await rec.endRecording().toImage(4, 4);
      final b = await img.toByteData(format: ui.ImageByteFormat.png);
      img.dispose();
      return b!.buffer.asUint8List();
    });
    final link = FakeLink();
    link.config!['profile'] = {
      'name': 'Taichi Mori',
      'since': '2026-12-04',
      'call': '峻哥',
      'avatar': 'avatar.png',
      'versions': [
        {'since': '2026-12-04', 'note': ''},
        {'since': '2026-12-07', 'note': '加了日报'},
      ],
    };
    await show(tester, link, prof: () => {...profile(), 'avatar': {'tag': 't1', 'data': base64Encode(png!)}});
    await tester.tap(tab('岗位'));
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-row-dir')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('host-ask-field')), '/Users/x/rapp/agent/new');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-write')));
    for (var i = 0; i < 6; i++) {
      await tester.pump();
    }
    final set = link.hostSets.single;
    expect(set['rev'], 'r1');
    expect(set['set'], {
      'profile': {
        'name': 'Taichi Mori',
        'since': '2026-12-04',
        'call': '峻哥',
        'versions': [
          {'since': '2026-12-04', 'note': ''},
          {'since': '2026-12-07', 'note': '加了日报'},
        ],
      },
    });
    expect(set['avatar'], base64Encode(png!));
    expect(find.byKey(const Key('host-changes')), findsNothing);
  });

  testWidgets('a Host component with no settings stored: AI 工具 and 启动命令 show the defaults, and the tool switches',
      (tester) async {
    final link = FakeLink(comps: FakeComps()..config = {});
    await show(tester, link);
    await tester.tap(tab('岗位'));
    await tester.pump();
    expect(find.text('Claude Code'), findsOneWidget);
    expect(find.text('claude'), findsOneWidget);
    expect(find.text('host'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-row-tool')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Codex').last);
    await tester.pumpAndSettle();
    expect(find.text('codex'), findsOneWidget);
    expect(find.text('启动命令是你自己写的，没改'), findsNothing);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.comps.sets.single, {'start': ['codex']});
    expect(link.hostSets.single['install'], 'codex');
  });

  testWidgets('a hand-edited rapp-host.json with odd types: the page still draws', (tester) async {
    final link = FakeLink()
      ..config = {
        'every_minutes': 20.0,
        'blocked_rounds': 'x',
        'watch': 'STATUS.md',
        'report': 'all',
        'profile': {'name': 'Taichi Mori', 'versions': 'one'},
      };
    await show(tester, link);
    expect(tester.takeException(), isNull);
    expect(find.textContaining('20 分钟'), findsOneWidget);
    await tester.tap(tab('岗位'));
    await tester.pump();
    expect(tester.takeException(), isNull);
    await tester.tap(tab('档案'));
    await tester.pump();
    expect(tester.takeException(), isNull);
    expect(find.text('—'), findsWidgets);
    expect(find.byKey(const Key('host-row-version')), findsOneWidget);
  });

  testWidgets('soul matrix: 12 sliders in 4 groups, the radar; landscape scrolls the sliders only, portrait on one screen', (tester) async {
    await show(tester, FakeLink());
    expect(find.text('巡检频率'), findsOneWidget, reason: 'landscape lands on 巡检');
    await tester.tap(tab('灵魂矩阵'));
    await tester.pump();
    expect(find.byType(StepSlider), findsNWidgets(12));
    for (final g in soulGroups) {
      expect(find.byKey(Key('soul-group-${g.name}')), findsOneWidget);
    }
    expect(find.text('多问我'), findsOneWidget, reason: '自主 at 2');
    expect(find.text('常报'), findsOneWidget, reason: '话少 at 2');
    expect(find.text('未设'), findsNWidgets(10));
    expect(find.byKey(const Key('soul-radar')), findsOneWidget);
    expect(find.text(soulNoteText), findsOneWidget);
    // A feature now, not an experiment (SF-261213-02): no 「实验」 label on the tab or by the radar.
    expect(find.text('实验'), findsNothing);
    // Rows of 48 (SF-261213-09): where the page is too low the sliders scroll, nothing else does.
    expect(tester.takeException(), isNull, reason: '灵魂矩阵 landscape');
    for (final s in tester.stateList<ScrollableState>(find.byType(Scrollable))) {
      if (s.position.maxScrollExtent > 0) expect(find.ancestor(of: find.byWidget(s.widget), matching: find.byKey(const Key('soul-scroll'))), findsOneWidget, reason: '灵魂矩阵 landscape');
    }
    await show(tester, FakeLink(), size: const Size(834, 1194));
    expect([for (final w in tester.widgetList<InkWell>(find.byWidgetPredicate((w) => w is InkWell && '${w.key}'.contains('host-tab-')))) '${w.key}'],
        ["[<'host-tab-档案'>]", "[<'host-tab-灵魂矩阵'>]", "[<'host-tab-模型'>]", "[<'host-tab-巡检'>]", "[<'host-tab-岗位'>]"]);
    await tester.tap(tab('灵魂矩阵'));
    await tester.pump();
    expect(find.byType(StepSlider), findsNWidgets(12));
    expectFits(tester, '灵魂矩阵 portrait');
    expect(find.text('实验'), findsNothing);
  });

  testWidgets('soul matrix: a slider is one change, and 写入 sends SOUL.md on its own', (tester) async {
    final link = FakeLink();
    await show(tester, link);
    await tester.tap(tab('灵魂矩阵'));
    await tester.pump();
    final track = find.descendant(of: find.byKey(const Key('soul-brevity')), matching: find.byKey(const Key('step-track')));
    final r = tester.getRect(track);
    await tester.tapAt(Offset(r.right - 10, r.center.dy));
    await tester.pump();
    expect(find.text('只报出事'), findsOneWidget);
    final humor = tester.getRect(find.descendant(of: find.byKey(const Key('soul-humor')), matching: find.byKey(const Key('step-track'))));
    await tester.tapAt(humor.center);
    await tester.pump();
    expect(find.text('改了 2 处'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-write')));
    await tester.pump();
    await tester.pump();
    expect(link.hostSets, [
      {'soul': {'rev': 's1', 'levels': {'brevity': 5, 'humor': 3}}},
    ]);
    expect(link.comps.sets, isEmpty);
    expect(find.byKey(const Key('host-changes')), findsNothing);
    expect(find.text('只报出事'), findsOneWidget);
  });

  testWidgets('soul matrix: held, a slider shows its whole sentence', (tester) async {
    await show(tester, FakeLink());
    await tester.tap(tab('灵魂矩阵'));
    await tester.pump();
    await tester.longPress(find.descendant(of: find.byKey(const Key('soul-autonomy')), matching: find.byKey(const Key('step-track'))));
    await tester.pump();
    expect(find.text(soulTraits.first.lines[1]), findsOneWidget);
  });

  testWidgets('soul matrix: a device from before it greys the sliders and says to upgrade', (tester) async {
    final link = FakeLink()..soul = null;
    await show(tester, link);
    await tester.tap(tab('灵魂矩阵'));
    await tester.pump();
    expect(find.text(hostOldText), findsOneWidget);
    for (final s in tester.widgetList<StepSlider>(find.byType(StepSlider))) {
      expect(s.onChanged, isNull, reason: s.label);
    }
    expect(find.text('未设'), findsNWidgets(12));
    // Rows of 48 (SF-261213-09): where the page is too low the sliders scroll, nothing else does.
    expect(tester.takeException(), isNull, reason: 'old 灵魂矩阵');
    for (final s in tester.stateList<ScrollableState>(find.byType(Scrollable))) {
      if (s.position.maxScrollExtent > 0) expect(find.ancestor(of: find.byWidget(s.widget), matching: find.byKey(const Key('soul-scroll'))), findsOneWidget, reason: 'old 灵魂矩阵');
    }
    // An old rApp throws on host_get altogether: the same.
    await show(tester, FakeLink()..getError = ServiceException('old version'));
    await tester.tap(tab('灵魂矩阵'));
    await tester.pump();
    expect(find.text(hostOldText), findsOneWidget);
  });

  group('范围 (who-directory spec §5.5)', () {
    Future<void> type(WidgetTester tester, String text) async {
      await tester.tap(tab('岗位'));
      await tester.pump();
      await tester.tap(find.byKey(const Key('host-row-scope')));
      await tester.pumpAndSettle();
      expect(find.text(hostScopeHint), findsOneWidget);
      await tester.enterText(find.byKey(const Key('host-ask-field')), text);
      await tester.tap(find.text('确定'));
      await tester.pumpAndSettle();
    }

    testWidgets('scope block saves text', (tester) async {
      final link = FakeLink();
      await show(tester, link);
      await tester.tap(tab('岗位'));
      await tester.pump();
      expect(find.text('范围'), findsOneWidget);
      expect(find.text('没写'), findsOneWidget);
      await type(tester, '公司电脑，跑 A 公司的项目');
      expect(find.text('改了 1 处'), findsOneWidget);
      expect(find.text('公司电脑，跑 A 公司的项目'), findsOneWidget);
      await tester.tap(find.byKey(const Key('host-write')));
      await tester.pump();
      await tester.pump();
      // On its own, at the revision read; nothing else is written.
      expect(link.hostSets, [
        {'scope': {'rev': 'c1', 'text': '公司电脑，跑 A 公司的项目'}},
      ]);
      expect(link.comps.sets, isEmpty);
      expect(find.byKey(const Key('host-changes')), findsNothing);
      expect(find.text('公司电脑，跑 A 公司的项目'), findsOneWidget);
    });

    testWidgets('scope block shows stale', (tester) async {
      final link = FakeLink()..scopeByHost = {'file': 'CORE.md', 'rev': 'c7', 'text': '个人电脑'};
      await show(tester, link);
      await type(tester, '公司电脑');
      await tester.tap(find.byKey(const Key('host-write')));
      await tester.pump();
      await tester.pump();
      // As the soul matrix says it: changed elsewhere, the newest taken, the edit kept for the next 写入.
      expect(find.text(hostStaleText), findsOneWidget);
      expect(find.text('改了 1 处'), findsOneWidget);
      expect(find.text('公司电脑'), findsOneWidget);
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('host-write')));
      await tester.pump();
      await tester.pump();
      expect(link.hostSets.last, {'scope': {'rev': 'c7', 'text': '公司电脑'}});
      expect(link.scope!['text'], '公司电脑');
    });

    testWidgets('a device from before the directory: no 范围 row', (tester) async {
      await show(tester, FakeLink()..scope = null);
      await tester.tap(tab('岗位'));
      await tester.pump();
      expect(find.byKey(const Key('host-row-scope')), findsNothing);
    });

    testWidgets('CORE.md that cannot be read: the row says why and cannot be opened', (tester) async {
      await show(tester, FakeLink()..scope = {'error': 'CORE.md 不是 UTF-8 文字'});
      await tester.tap(tab('岗位'));
      await tester.pump();
      expect(find.text('读不到 CORE.md，请直接打开文件看看'), findsOneWidget);
      expect(find.textContaining('UTF-8'), findsNothing);
      expect(tester.widget<InkWell>(find.byKey(const Key('host-row-scope'))).onTap, isNull);
    });
  });

  testWidgets('a phone: every tab draws, the tabs on a row of their own', (tester) async {
    await show(tester, FakeLink(), size: const Size(390, 844));
    expect(tester.takeException(), isNull);
    expect(find.text('这一期工时'), findsOneWidget);
    expect(tester.state<ScrollableState>(find.descendant(of: find.byKey(const Key('host-tabs-scroll')), matching: find.byType(Scrollable))).position.maxScrollExtent, 0,
        reason: 'all five tabs show');
    for (final name in ['灵魂矩阵', '模型', '巡检', '岗位', '档案']) {
      await tester.tap(tab(name));
      await tester.pump();
      expect(tester.takeException(), isNull, reason: name);
    }
    expect(find.text('14 天在岗 · 平均 88%'), findsOneWidget);
  });

  group('模型 (model tier spec §5)', () {
    final table = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    final saved = ModelTable.current;
    setUp(() => ModelTable.current = table);
    tearDown(() => ModelTable.current = saved);

    Future<void> open(WidgetTester tester, FakeLink link, {Size size = const Size(1194, 834)}) async {
      await show(tester, link, size: size);
      await tester.tap(tab(modelsTab));
      await tester.pump();
    }

    Finder row(String which) => find.byKey(Key('models-row-$which'));
    Finder cell(String vendor, Tier tier) => find.byKey(Key('models-cell-$vendor-${tier.name}'));
    Map? sent(FakeLink link) => link.hostSets.lastOrNull?['models'] as Map?;
    // A cell's words as they read: its no-break spaces and word joiners are only there to keep 「· depth」 with the last word.
    Finder cellText(String s) => find.byWidgetPredicate(
        (w) => w is RichText && w.text.toPlainText().replaceAll('\u{a0}', ' ').replaceAll('\u{2060}', '') == s,
        description: 'cell text "$s"');

    testWidgets('rows with the maker, the model, the depth and the tier; 确认 sends the rev and confirm', (tester) async {
      final link = FakeLink();
      await open(tester, link);
      expect(tester.takeException(), isNull);
      expect(cellText('Opus 5.6 · H'), findsOneWidget);
      expect(cellText('GPT-6.2 Sol · H'), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('models-vendor-anthropic')), matching: find.byKey(const Key('vendor-mark-anthropic'))), findsOneWidget);
      expect(find.descendant(of: cell('anthropic', Tier.mid), matching: row('anthropic/claude-sonnet-5-6·H')), findsOneWidget);
      // The four tiers' boxes head the columns; no box on a row any more.
      expect(find.byType(ModelTierBox), findsNWidgets(4));
      expect(find.text('- 写代码：强\n- 查资料：中'), findsOneWidget);
      expect(find.text(hostModelsUnconfirmedText), findsOneWidget);
      await tester.tap(find.byKey(const Key('models-confirm')));
      await tester.pump();
      await tester.pump();
      expect(link.hostSets, [
        {'models': {'rev': 'm1', 'confirm': true}},
      ]);
      expect(find.text(hostModelsConfirmedText), findsOneWidget);
      expect(find.byKey(const Key('models-confirm')), findsNothing);
      // Not the page's 写入.
      expect(find.byKey(const Key('host-changes')), findsNothing);
    });

    testWidgets('a model tapped picks a model (SF-261214-02): its maker\'s, its cell\'s tier first, it checked; the pick takes its place', (tester) async {
      final link = FakeLink();
      await open(tester, link);
      await tester.tap(row('anthropic/claude-sonnet-5-6·H'));
      await tester.pumpAndSettle();
      final dialog = find.byType(SimpleDialog);
      expect(find.descendant(of: dialog, matching: find.text('Anthropic · 中档')), findsOneWidget);
      final options = [
        for (final w in tester.widgetList(find.descendant(of: dialog, matching: find.byWidgetPredicate((w) => '${w.key}'.contains('models-add-option-')))))
          (w.key! as ValueKey<String>).value.substring('models-add-option-'.length),
      ];
      expect(options.where((o) => !o.startsWith('anthropic/')), isEmpty, reason: 'Anthropic\'s only: $options');
      expect(options.first, 'anthropic/claude-sonnet-5-6·H', reason: 'what the table has in 中 first');
      expect(options, isNot(contains('anthropic/claude-opus-5-6·H')), reason: 'in the table already');
      // The tapped one is checked.
      expect(find.descendant(of: find.byKey(const Key('models-add-option-anthropic/claude-sonnet-5-6·H')), matching: find.byKey(const Key('models-current'))), findsOneWidget);
      expect(find.byKey(const Key('models-current')), findsOneWidget);
      // No tier box by the models: the column is the tier. The four boxes are 「放到别的档」.
      expect(find.descendant(of: dialog, matching: find.byType(ModelTierBox)), findsNWidgets(4));
      expect(find.text('放到别的档'), findsOneWidget);
      expect(find.text('删掉 Sonnet 5.6 · H'), findsOneWidget);
      // The same one: nothing written.
      await tester.tap(find.byKey(const Key('models-add-option-anthropic/claude-sonnet-5-6·H')));
      await tester.pumpAndSettle();
      expect(link.hostSets, isEmpty);
      await tester.tap(row('anthropic/claude-sonnet-5-6·H'));
      await tester.pumpAndSettle();
      final haiku = find.byKey(const Key('models-add-option-anthropic/claude-haiku-5-5·M'));
      await tester.ensureVisible(haiku);
      await tester.tap(haiku);
      await tester.pumpAndSettle();
      expect(sent(link), {
        'rev': 'm1',
        'rows': [
          {'vendor': 'anthropic', 'model': 'claude-opus-5-6', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'anthropic', 'model': 'claude-haiku-5-5', 'effort': 'M', 'tier': 'mid'},
          {'vendor': 'openai', 'model': 'gpt-6.2-sol', 'effort': 'H', 'tier': 'strong'},
        ],
        'confirm': true,
      });
      expect(find.descendant(of: cell('anthropic', Tier.mid), matching: row('anthropic/claude-haiku-5-5·M')), findsOneWidget);
      expect(row('anthropic/claude-sonnet-5-6·H'), findsNothing);
    });

    testWidgets('a model tapped: 放到别的档 moves it to that column; 删掉 drops it', (tester) async {
      final link = FakeLink();
      await open(tester, link);
      await tester.tap(row('anthropic/claude-sonnet-5-6·H'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('models-tier-top')));
      await tester.pumpAndSettle();
      expect(sent(link), {
        'rev': 'm1',
        'rows': [
          {'vendor': 'anthropic', 'model': 'claude-opus-5-6', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'anthropic', 'model': 'claude-sonnet-5-6', 'effort': 'H', 'tier': 'top'},
          {'vendor': 'openai', 'model': 'gpt-6.2-sol', 'effort': 'H', 'tier': 'strong'},
        ],
        'confirm': true,
      });
      // It moved to the 顶级 column.
      expect(find.descendant(of: cell('anthropic', Tier.top), matching: row('anthropic/claude-sonnet-5-6·H')), findsOneWidget);
      expect(find.descendant(of: cell('anthropic', Tier.mid), matching: row('anthropic/claude-sonnet-5-6·H')), findsNothing);
      await tester.tap(row('openai/gpt-6.2-sol·H'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('models-delete')));
      await tester.pumpAndSettle();
      expect(sent(link)!['rev'], 'm1+');
      expect((sent(link)!['rows'] as List).length, 2);
      expect(row('openai/gpt-6.2-sol·H'), findsNothing);
    });

    testWidgets('opencode: the Host\'s tool lists its own models; the choosers offer those, by maker (SF-261214-02)', (tester) async {
      final link = FakeLink()
        ..models = modelsFixture(rows: [
          {'vendor': 'anthropic', 'model': 'opencode/claude-opus-5-6', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'glm', 'model': 'opencode/glm-5.3', 'effort': 'H', 'tier': 'mid'},
          {'vendor': 'qwen', 'model': 'qwen3-max', 'effort': 'H', 'tier': 'strong'},
        ])
        ..extra = {
          'model_list': {
            'prog': 'opencode',
            'models': [
              for (final id in ['opencode/claude-opus-5-6', 'opencode/claude-sonnet-5-6', 'opencode/claude-opus-4-5', 'opencode/glm-5.3', 'opencode/glm-5.3-flash'])
                {'id': id, 'name': null},
            ],
          },
        };
      await open(tester, link);
      expect(tester.takeException(), isNull);
      expect(cellText('Opus 5.6 · H'), findsOneWidget, reason: 'the table\'s name for opencode\'s id');
      expect(cellText('glm-5.3 · H'), findsOneWidget, reason: 'without its provider');
      // 「＋」 where the tool has a model of that maker, a maker the table does not know too; none for qwen, which it lacks.
      expect(find.byKey(const Key('models-add-glm-top')), findsOneWidget);
      expect(find.byKey(const Key('models-add-anthropic-top')), findsOneWidget);
      expect(find.byKey(const Key('models-add-qwen-top')), findsNothing);
      await tester.tap(row('anthropic/opencode/claude-opus-5-6·H'));
      await tester.pumpAndSettle();
      final options = [
        for (final w in tester.widgetList(find.byWidgetPredicate((w) => '${w.key}'.contains('models-add-option-'))))
          (w.key! as ValueKey<String>).value.substring('models-add-option-'.length),
      ];
      expect(options, ['anthropic/opencode/claude-opus-5-6·H', 'anthropic/opencode/claude-opus-4-5·H', 'anthropic/opencode/claude-sonnet-5-6·H'],
          reason: 'opencode\'s three, not the table\'s Fable or Haiku; 强 first');
      await tester.tap(find.byKey(const Key('models-add-option-anthropic/opencode/claude-sonnet-5-6·H')));
      await tester.pumpAndSettle();
      expect((sent(link)!['rows'] as List).first, {'vendor': 'anthropic', 'model': 'opencode/claude-sonnet-5-6', 'effort': 'H', 'tier': 'strong'});
      await tester.tap(find.byKey(const Key('models-add-glm-top')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('models-add-option-glm/opencode/glm-5.3-flash·H')), findsOneWidget);
      expect(find.byKey(const Key('models-add-option-glm/opencode/glm-5.3·H')), findsNothing, reason: 'in the table already');
    });

    for (final size in const [Size(390, 844), Size(834, 1194)]) {
      testWidgets('$size (a phone, an iPad portrait): a model tapped opens the same chooser, nothing over', (tester) async {
        final link = FakeLink();
        await open(tester, link, size: size);
        await tester.ensureVisible(row('anthropic/claude-sonnet-5-6·H'));
        await tester.tap(row('anthropic/claude-sonnet-5-6·H'));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull, reason: '$size');
        expect(find.byKey(const Key('models-current')), findsOneWidget);
        // The list scrolls; 「放到别的档」 and 删掉 under it.
        await tester.ensureVisible(find.byKey(const Key('models-delete')));
        await tester.pumpAndSettle();
        for (final tier in Tier.values) {
          expect(tester.getRect(find.byKey(Key('models-tier-${tier.name}'))).right, lessThanOrEqualTo(size.width), reason: '$size $tier');
        }
        await tester.tap(find.byKey(const Key('models-tier-light')));
        await tester.pumpAndSettle();
        expect(sent(link)!['rows'], anyElement({'vendor': 'anthropic', 'model': 'claude-sonnet-5-6', 'effort': 'H', 'tier': 'light'}));
      });
    }

    testWidgets('no list from the device (an older one, or claude): the table, as before', (tester) async {
      final link = FakeLink()..extra = {'model_list': null};
      await open(tester, link);
      await tester.tap(find.byKey(const Key('models-add')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('models-add-option-anthropic/claude-sonnet-5-6·XH')), findsOneWidget);
      expect(find.byKey(const Key('models-add-more-google')), findsOneWidget);
    });

    testWidgets('加一个: 强·H and 中·H first, MX, 0 and L folded under 更多; the pick goes in at the table\'s tier', (tester) async {
      final link = FakeLink()
        ..models = modelsFixture(rows: [
          {'vendor': 'anthropic', 'model': 'claude-haiku-5-5', 'effort': 'M', 'tier': 'light'},
        ]);
      await open(tester, link);
      await tester.tap(find.byKey(const Key('models-add')));
      await tester.pumpAndSettle();
      final keys = [
        for (final w in tester.widgetList(find.byWidgetPredicate((w) => '${w.key}'.contains('models-add-option-anthropic/'))))
          (w.key! as ValueKey<String>).value.substring('models-add-option-'.length),
      ];
      expect(keys.take(2), ['anthropic/claude-opus-5-6·H', 'anthropic/claude-sonnet-5-6·H']);
      expect(keys, isNot(contains('anthropic/claude-haiku-5-5·M')));
      expect(keys.where((k) => k.endsWith('·MX') || k.endsWith('·0') || k.endsWith('·L')), isEmpty);
      await tester.ensureVisible(find.byKey(const Key('models-add-more-anthropic')));
      await tester.tap(find.byKey(const Key('models-add-more-anthropic')));
      await tester.pumpAndSettle();
      final fable = find.byKey(const Key('models-add-option-anthropic/claude-fable-5-2·MX'));
      await tester.ensureVisible(fable);
      await tester.tap(fable);
      await tester.pumpAndSettle();
      expect(sent(link), {
        'rev': 'm1',
        'rows': [
          {'vendor': 'anthropic', 'model': 'claude-haiku-5-5', 'effort': 'M', 'tier': 'light'},
          {'vendor': 'anthropic', 'model': 'claude-fable-5-2', 'effort': 'MX', 'tier': 'top'},
        ],
        'confirm': true,
      });
      expect(find.descendant(of: cell('anthropic', Tier.top), matching: cellText('Fable 5.2 · MX')), findsOneWidget);
    });

    testWidgets('加一个 stays above the page\'s foot (「重新上岗…」) and scrolls to its last line', (tester) async {
      for (final size in const [Size(1440, 900), Size(1133, 744), Size(1194, 834)]) {
        final link = FakeLink()
          ..models = modelsFixture(rows: [
            {'vendor': 'anthropic', 'model': 'claude-haiku-5-5', 'effort': 'M', 'tier': 'light'},
          ]);
        await open(tester, link, size: size);
        await tester.tap(find.byKey(const Key('models-add')));
        await tester.pumpAndSettle();
        final dialog = tester.getRect(find.descendant(of: find.byType(SimpleDialog), matching: find.byType(Material)).first);
        final foot = tester.getRect(find.byKey(const Key('host-rounds')));
        expect(dialog.bottom, lessThanOrEqualTo(foot.top), reason: '$size: $dialog over $foot');
        final options = find.byWidgetPredicate((w) => '${w.key}'.startsWith('[<\'models-add-'));
        final last = options.last;
        await tester.ensureVisible(last);
        await tester.pumpAndSettle();
        expect(tester.getRect(last).bottom, lessThanOrEqualTo(dialog.bottom), reason: '$size');
        await tester.tapAt(const Offset(4, 4));
        await tester.pumpAndSettle();
      }
    });

    testWidgets('哪类活用哪一档: edited in a dialog of several lines, sent with confirm', (tester) async {
      final link = FakeLink();
      await open(tester, link);
      await tester.tap(find.byKey(const Key('models-uses')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('host-ask-field')), '- 都用强\n- 批量的用轻');
      await tester.tap(find.text('确定'));
      await tester.pumpAndSettle();
      expect(sent(link), {'rev': 'm1', 'uses': '- 都用强\n- 批量的用轻', 'confirm': true});
      expect(find.text('- 都用强\n- 批量的用轻'), findsOneWidget);
    });

    testWidgets('lines not read: listed, 确认 greyed; 删掉读不懂的行 writes the rows unconfirmed', (tester) async {
      final link = FakeLink()
        ..models = modelsFixture(errors: [
          {'line': 9, 'text': '| Anthropic | opus |', 'why': '要有 4 格：厂家、型号、深度、档'},
        ]);
      await open(tester, link);
      expect(find.text(hostModelsErrorsText), findsOneWidget);
      expect(find.text('第 9 行：| Anthropic | opus |（要有 4 格：厂家、型号、深度、档）'), findsOneWidget);
      expect(tester.widget<FilledButton>(find.byKey(const Key('models-confirm'))).onPressed, isNull);
      // Rows are not edited while lines are unread: writing them would drop those lines unseen.
      expect(tester.widget<InkWell>(row('anthropic/claude-opus-5-6·H')).onTap, isNull);
      await tester.tap(find.byKey(const Key('models-drop-bad')));
      await tester.pump();
      await tester.pump();
      // Said so: the device writes no rows over lines it could not read otherwise.
      expect(sent(link), {'rev': 'm1', 'rows': modelsFixture()['rows'], 'drop_unreadable': true});
      expect(find.text(hostModelsUnconfirmedText), findsOneWidget);
      expect(tester.widget<FilledButton>(find.byKey(const Key('models-confirm'))).onPressed, isNotNull);
    });

    testWidgets('stale: the page takes what the Host wrote and says so', (tester) async {
      final link = FakeLink();
      await open(tester, link);
      link.modelsByHost = {
        ...modelsFixture(rows: [
          {'vendor': 'deepseek', 'model': 'deepseek-v4-pro', 'effort': 'H', 'tier': 'strong'},
        ]),
        'rev': 'm7',
      };
      await tester.tap(find.byKey(const Key('models-confirm')));
      await tester.pump();
      await tester.pump();
      expect(find.text(hostModelsStaleText), findsOneWidget);
      expect(cellText('V4 Pro · H'), findsOneWidget);
      expect(cellText('Opus 5.6 · H'), findsNothing);
      await tester.tap(find.byKey(const Key('models-confirm')));
      await tester.pump();
      await tester.pump();
      expect(sent(link), {'rev': 'm7', 'confirm': true});
      expect(find.text(hostModelsConfirmedText), findsOneWidget);
    });

    testWidgets('a device from before it: greyed, says to upgrade', (tester) async {
      final link = FakeLink()..models = null;
      await open(tester, link);
      expect(find.text(hostOldText), findsOneWidget);
      expect(tester.widget<TextButton>(find.byKey(const Key('models-add'))).onPressed, isNull);
      expect(find.byKey(const Key('models-confirm')), findsNothing);
    });


    /// The cases of the mock (SF-261213-03): two models in a cell, empty cells, a maker the table does not know, the
    /// longest name; in an order the matrix must put right (qwen and DeepSeek first, Opus H before XH).
    Map<String, dynamic> cases() => modelsFixture(confirmed: true, rows: [
          {'vendor': 'qwen', 'model': 'qwen3-max', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'deepseek', 'model': 'deepseek-v4-pro', 'effort': 'MX', 'tier': 'top'},
          {'vendor': 'deepseek', 'model': 'deepseek-v4-pro', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'deepseek', 'model': 'deepseek-v4.1-flash', 'effort': 'H', 'tier': 'mid'},
          {'vendor': 'anthropic', 'model': 'claude-fable-5-2', 'effort': 'H', 'tier': 'top'},
          {'vendor': 'anthropic', 'model': 'claude-opus-5-6', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'anthropic', 'model': 'claude-opus-5-6', 'effort': 'XH', 'tier': 'strong'},
          {'vendor': 'anthropic', 'model': 'claude-sonnet-5-6', 'effort': 'H', 'tier': 'mid'},
          {'vendor': 'anthropic', 'model': 'claude-haiku-5-5', 'effort': 'M', 'tier': 'light'},
          {'vendor': 'openai', 'model': 'gpt-6.2-astra', 'effort': 'H', 'tier': 'top'},
          {'vendor': 'openai', 'model': 'gpt-6.2-sol', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'openai', 'model': 'gpt-6-luna', 'effort': 'M', 'tier': 'light'},
          {'vendor': 'google', 'model': 'gemini-4-carbon', 'effort': 'H', 'tier': 'top'},
          {'vendor': 'google', 'model': 'gemini-4-neon', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'google', 'model': 'gemini-4-hydrogen', 'effort': 'H', 'tier': 'mid'},
          {'vendor': 'google', 'model': 'gemini-3.5-flash-lite', 'effort': 'L', 'tier': 'light'},
          {'vendor': 'google', 'model': 'gemini-3.5-flash-lite', 'effort': 'M', 'tier': 'light'},
        ]);

    testWidgets('matrix: four tier heads, 强 marked 默认; a line a maker, in the table\'s order; cells 「model · depth」 without the maker', (tester) async {
      await open(tester, FakeLink()..models = cases());
      expect(tester.takeException(), isNull);
      final heads = [for (final tier in Tier.values) find.byKey(Key('models-head-${tier.name}'))];
      for (final (i, tier) in Tier.values.indexed) {
        expect(tester.widget<ModelTierBox>(find.descendant(of: heads[i], matching: find.byType(ModelTierBox))).tier, tier);
        if (i > 0) expect(tester.getTopLeft(heads[i]).dx, greaterThan(tester.getTopLeft(heads[i - 1]).dx));
      }
      expect(find.byType(ModelTierBox), findsNWidgets(4), reason: 'the heads only');
      expect(find.descendant(of: heads[Tier.strong.index], matching: find.text('默认')), findsOneWidget);
      // One line a maker: the table's makers in its order, one it does not know last.
      final lines = ['anthropic', 'openai', 'google', 'deepseek', 'qwen'];
      expect(find.byWidgetPredicate((w) => '${w.key}'.startsWith("[<'models-line-")), findsNWidgets(lines.length));
      for (var i = 1; i < lines.length; i++) {
        expect(tester.getTopLeft(find.byKey(Key('models-line-${lines[i]}'))).dy, greaterThan(tester.getTopLeft(find.byKey(Key('models-line-${lines[i - 1]}'))).dy));
      }
      for (final (id, name) in const [('anthropic', 'Anthropic'), ('openai', 'OpenAI'), ('google', 'Google'), ('deepseek', 'DeepSeek')]) {
        expect(find.descendant(of: find.byKey(Key('models-vendor-$id')), matching: find.text(name)), findsOneWidget);
        expect(find.descendant(of: find.byKey(Key('models-vendor-$id')), matching: find.byKey(Key('vendor-mark-$id'))), findsOneWidget);
      }
      // 「V4 Pro」, not 「DeepSeek V4 Pro」; 「GPT」 and 「Gemini」 are the model's own.
      expect(find.descendant(of: cell('deepseek', Tier.strong), matching: cellText('V4 Pro · H')), findsOneWidget);
      expect(find.descendant(of: cell('deepseek', Tier.top), matching: cellText('V4 Pro · MX')), findsOneWidget);
      expect(find.descendant(of: cell('deepseek', Tier.mid), matching: cellText('V4.1 Flash · H')), findsOneWidget);
      expect(find.descendant(of: cell('openai', Tier.strong), matching: cellText('GPT-6.2 Sol · H')), findsOneWidget);
      expect(find.descendant(of: cell('google', Tier.mid), matching: cellText('Gemini 4 Hydrogen · H')), findsOneWidget);
      final words = [
        for (final w in tester.widgetList<RichText>(find.descendant(of: find.byKey(const Key('models-matrix')), matching: find.byType(RichText))))
          w.text.toPlainText().replaceAll('\u{a0}', ' ').replaceAll('\u{2060}', ''),
      ];
      expect(words.where((s) => s.contains('DeepSeek V4') || s.contains('Anthropic ') || s.contains('OpenAI ')), isEmpty);
      expect(words.where((s) => RegExp(r' · (0|L|M|H|XH|MX)$').hasMatch(s)).length, 17, reason: 'every row in a cell: $words');
    });

    testWidgets('two models in a cell: one over the other, the deeper on top, each tapped on its own', (tester) async {
      final link = FakeLink()..models = cases();
      await open(tester, link);
      final xh = row('anthropic/claude-opus-5-6·XH'), h = row('anthropic/claude-opus-5-6·H');
      expect(find.descendant(of: cell('anthropic', Tier.strong), matching: xh), findsOneWidget);
      expect(find.descendant(of: cell('anthropic', Tier.strong), matching: h), findsOneWidget);
      expect(tester.getRect(xh).bottom, lessThanOrEqualTo(tester.getRect(h).top), reason: 'XH over H, though MODELS.md has H first');
      expect(tester.getTopLeft(xh).dx, tester.getTopLeft(h).dx);
      final m = row('google/gemini-3.5-flash-lite·M'), l = row('google/gemini-3.5-flash-lite·L');
      expect(tester.getRect(m).bottom, lessThanOrEqualTo(tester.getRect(l).top), reason: 'M over L');
      // The other cells of the line sit in its middle.
      expect((tester.getCenter(row('anthropic/claude-sonnet-5-6·H')).dy - tester.getCenter(cell('anthropic', Tier.mid)).dy).abs(), lessThan(1));
      for (final (which, id) in [(h, 'anthropic/claude-opus-5-6·H'), (xh, 'anthropic/claude-opus-5-6·XH')]) {
        await tester.tap(which);
        await tester.pumpAndSettle();
        expect(find.descendant(of: find.byKey(Key('models-add-option-$id')), matching: find.byKey(const Key('models-current'))), findsOneWidget);
        await tester.tap(find.byKey(const Key('models-tier-strong')));
        await tester.pumpAndSettle();
      }
      expect(link.hostSets, isEmpty, reason: 'the same tier: nothing to write');
    });

    testWidgets('an empty cell: 「＋」 lists that maker\'s models only, the pick goes into that tier; a maker not known: no icon, and no 「＋」 without a tool\'s list', (tester) async {
      final link = FakeLink()..models = cases();
      await open(tester, link);
      Iterable<String> keys(String prefix) => [
            for (final w in tester.widgetList(find.byWidgetPredicate((w) => w.key is ValueKey<String> && (w.key! as ValueKey<String>).value.startsWith(prefix))))
              (w.key! as ValueKey<String>).value,
          ];
      expect(keys('models-add-').where((k) => !k.startsWith('models-add-option')).toSet(), {'models-add-openai-mid', 'models-add-deepseek-light'});
      expect(find.descendant(of: find.byKey(const Key('models-vendor-qwen')), matching: find.byType(VendorMark)), findsNothing);
      expect(find.descendant(of: find.byKey(const Key('models-vendor-qwen')), matching: find.text('qwen')), findsOneWidget);
      expect(find.descendant(of: cell('qwen', Tier.strong), matching: cellText('qwen3-max · H')), findsOneWidget);
      await tester.tap(find.byKey(const Key('models-add-openai-mid')));
      await tester.pumpAndSettle();
      expect(find.text('加到中档'), findsOneWidget);
      final options = keys('models-add-option-').toList();
      expect(options, isNotEmpty);
      expect(options.where((k) => !k.startsWith('models-add-option-openai/')), isEmpty, reason: 'OpenAI\'s only: $options');
      expect(options.first, 'models-add-option-openai/gpt-6.2-sol·M', reason: 'what the table has in 中 first');
      expect(find.descendant(of: find.byType(SimpleDialog), matching: find.byType(ModelTierBox)), findsNothing);
      // A model the table has in another tier still goes where the 「＋」 was.
      final luna = find.byKey(const Key('models-add-option-openai/gpt-6-luna·H'));
      await tester.ensureVisible(luna);
      await tester.tap(luna);
      await tester.pumpAndSettle();
      final rows = sent(link)!['rows'] as List;
      expect(rows.last, {'vendor': 'openai', 'model': 'gpt-6-luna', 'effort': 'H', 'tier': 'mid'});
      expect(rows.length, 18);
      expect(sent(link)!['confirm'], true);
      expect(find.descendant(of: cell('openai', Tier.mid), matching: row('openai/gpt-6-luna·H')), findsOneWidget);
      expect(find.byKey(const Key('models-add-openai-mid')), findsNothing);
    });

    testWidgets('a model tapped: 放到别的档 there and back; MODELS.md reads back as it was', (tester) async {
      final link = FakeLink();
      final before = HostModels.from(link.models!).rows.map((r) => r.toJson()).toList();
      await open(tester, link);
      await tester.tap(row('anthropic/claude-sonnet-5-6·H'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('models-delete')), findsOneWidget);
      expect(find.descendant(of: find.byType(SimpleDialog), matching: find.byType(ModelTierBox)), findsNWidgets(4));
      await tester.tap(find.byKey(const Key('models-tier-light')));
      await tester.pumpAndSettle();
      expect(find.descendant(of: cell('anthropic', Tier.light), matching: row('anthropic/claude-sonnet-5-6·H')), findsOneWidget);
      // What went is what the device keeps, and what the page shows again.
      expect(link.models!['rows'], sent(link)!['rows']);
      await tester.tap(row('anthropic/claude-sonnet-5-6·H'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('models-tier-mid')));
      await tester.pumpAndSettle();
      expect(find.descendant(of: cell('anthropic', Tier.mid), matching: row('anthropic/claude-sonnet-5-6·H')), findsOneWidget);
      expect(sent(link)!['rows'], before, reason: 'moved there and back: the same rows in the same order');
      expect(HostModels.from(link.models!).rows.map((r) => r.toJson()).toList(), before);
    });

    for (final (what, size, platform, wide) in const [
      ('Mac 1280', Size(1280, 820), TargetPlatform.macOS, true),
      ('Mac 1700', Size(1700, 1000), TargetPlatform.macOS, true),
      ('Mac 2400', Size(2400, 1300), TargetPlatform.macOS, true),
      ('iPad landscape 1194', Size(1194, 834), TargetPlatform.iOS, true),
      ('iPad portrait 834', Size(834, 1194), TargetPlatform.iOS, false),
    ]) {
      testWidgets('$what: the matrix across the page, nothing over; a long name wraps with 「· depth」 on its last word', (tester) async {
        await show(tester, FakeLink()..models = cases(), size: size, platform: platform);
        await tester.tap(tab(modelsTab));
        await tester.pump();
        expect(tester.takeException(), isNull);
        final matrix = tester.getRect(find.byKey(const Key('models-matrix')));
        final pad = wide ? 28.0 : 24.0;
        expect(matrix.left, closeTo(pad, 1));
        expect(matrix.right, closeTo(size.width - pad, 1), reason: 'across the page, no cap on its width');
        for (final tier in Tier.values) {
          expect(tester.getRect(cell('google', tier)).right, lessThanOrEqualTo(matrix.right + .5));
        }
        // 「哪类活用哪一档」 under the matrix, as wide.
        expect(tester.getTopLeft(find.text('USES')).dy, greaterThan(matrix.bottom));
        expect(tester.getRect(find.byKey(const Key('models-uses'))).width, closeTo(matrix.width, 1));
        final vendor = find.byKey(const Key('models-vendor-anthropic'));
        final icon = tester.getRect(find.descendant(of: vendor, matching: find.byKey(const Key('vendor-mark-anthropic'))));
        final name = tester.getRect(find.byKey(const Key('models-vendor-name-anthropic')));
        if (wide) {
          expect((icon.center.dy - name.center.dy).abs(), lessThan(2), reason: 'icon and name on one line');
          expect(icon.right, lessThan(name.left));
        } else {
          expect(tester.getSize(vendor).width, 76);
          expect(icon.bottom, lessThanOrEqualTo(name.top), reason: 'icon over the name');
        }
        // The longest name: 「· M」 stays with 「Flash-Lite」 wherever it wraps.
        final longest = cellText('Gemini 3.5 Flash-Lite · M');
        final p = tester.renderObject<RenderParagraph>(longest);
        final text = p.text.toPlainText();
        double lineOf(int i) => p.getOffsetForCaret(TextPosition(offset: i), Rect.zero).dy;
        final flash = text.indexOf('Flash');
        final tail = p.getBoxesForSelection(TextSelection(baseOffset: flash, extentOffset: text.length)).fold(0.0, (a, b) => a + b.right - b.left);
        // Where 「Flash-Lite · M」 fits a line at all (the test font's glyphs are wider than real ones: not in a portrait cell).
        if (tail <= p.size.width) expect(lineOf(flash), lineOf(text.length - 1), reason: 'Flash-Lite · M on one line');
        if (size.width < 1300) {
          expect(p.size.height, greaterThan(p.preferredLineHeight * 1.5), reason: 'it wraps in the test font');
          if (wide) expect(tail, lessThanOrEqualTo(p.size.width));
        }
        expect(p.didExceedMaxLines, isFalse);
      });
    }

    testWidgets('a phone: one column', (tester) async {
      await open(tester, FakeLink(), size: const Size(390, 844));
      expect(tester.takeException(), isNull);
      expect(tester.getTopLeft(find.text('USES')).dy, greaterThan(tester.getTopLeft(find.text('MODELS')).dy));
    });
  });

  group('写入即生效 (apply-now spec §3)', () {

    testWidgets('写入 then apply: 已生效, and the footer no longer says 下一轮', (tester) async {
      final link = FakeLink()..actReplies.add({'ok': true, 'act': 'apply', 'told': true});
      await show(tester, link);
      expect(find.textContaining('下一轮生效'), findsNothing);
      expect(find.text('Host 不能改这一页'), findsOneWidget);
      await tester.tap(find.byKey(const Key('host-patrol')));
      await tester.pump();
      await writeOnce(tester);
      await pumpUntil(tester, () => find.text('已生效 · 已告诉 Host 重读').evaluate().isNotEmpty);
      expect(link.acts, [
        {'act': 'apply', 'parts': ['patrol']},
      ]);
      expect(find.byKey(const Key('host-apply-problem')), findsNothing);
    });

    testWidgets('not taken: a banner with 重试 and 退回上次; 退回上次 writes back what was there', (tester) async {
      final link = FakeLink()..actReplies.add({'ok': false, 'act': 'apply', 'error': 'Host 的目录不见了'});
      await show(tester, link);
      expect(link.comps.config['patrol'], true);
      await tester.tap(find.byKey(const Key('host-patrol')));
      await tester.pump();
      await writeOnce(tester);
      await pumpUntil(tester, () => find.byKey(const Key('host-apply-problem')).evaluate().isNotEmpty);
      expect(find.text('没生效：Host 的目录不见了'), findsOneWidget);
      expect(link.comps.config['patrol'], false);
      // It stays while the page is used.
      await tester.tap(tab('岗位'));
      await tester.pump();
      expect(find.byKey(const Key('host-apply-retry')), findsOneWidget);
      await tester.tap(find.byKey(const Key('host-apply-back')));
      await pumpUntil(tester, () => find.byKey(const Key('host-apply-problem')).evaluate().isEmpty);
      expect(link.comps.config['patrol'], true);
      expect(link.acts.last, {'act': 'apply', 'parts': ['patrol']});
      expect(link.acts, hasLength(2));
      await pumpUntil(tester, () => find.text(hostBackText).evaluate().isNotEmpty);
    });

    testWidgets('重试 applies again; the banner goes once it takes', (tester) async {
      final link = FakeLink()
        ..actReplies.addAll([
          {'ok': false, 'act': 'apply', 'error': '文字终端没有打开'},
          {'ok': true, 'act': 'apply'},
        ]);
      await show(tester, link);
      await tester.tap(find.byKey(const Key('host-patrol')));
      await tester.pump();
      await writeOnce(tester);
      await pumpUntil(tester, () => find.text('没生效：文字终端没有打开').evaluate().isNotEmpty);
      await tester.tap(find.byKey(const Key('host-apply-retry')));
      await pumpUntil(tester, () => find.byKey(const Key('host-apply-problem')).evaluate().isEmpty);
      expect(link.acts, hasLength(2));
      expect(link.comps.sets, hasLength(1), reason: 'the component part went the first time');
      await pumpUntil(tester, () => find.text('已生效').evaluate().isNotEmpty);
    });

    testWidgets('a 退回 that fails too: only the reason', (tester) async {
      final link = FakeLink()
        ..actReplies.addAll([
          {'ok': false, 'act': 'apply', 'error': '巡检出错了，已经告诉 Host'},
          {'ok': false, 'act': 'apply', 'error': '另一轮巡检正在跑，等一会儿再试'},
        ]);
      await show(tester, link);
      await tester.tap(find.byKey(const Key('host-patrol')));
      await tester.pump();
      await writeOnce(tester);
      await pumpUntil(tester, () => find.byKey(const Key('host-apply-back')).evaluate().isNotEmpty);
      await tester.tap(find.byKey(const Key('host-apply-back')));
      await pumpUntil(tester, () => find.text('没退回去：另一轮巡检正在跑，等一会儿再试').evaluate().isNotEmpty);
      expect(find.byKey(const Key('host-apply-retry')), findsNothing);
      expect(find.byKey(const Key('host-apply-back')), findsNothing);
    });
  });

  group('立即上岗 / 重新上岗 (apply-now spec §4)', () {
    testWidgets('at work: 重新上岗… asks, says it would cut off the work, and says how it went', (tester) async {
      final link = FakeLink()..busy = '干活';
      await show(tester, link);
      expect(find.byKey(const Key('host-onboard-now')), findsNothing);
      await tester.tap(find.byKey(const Key('host-restart')));
      await tester.pumpAndSettle();
      final q = tester.widget<Text>(find.byKey(const Key('host-restart-question'))).data!;
      expect(q, endsWith('它的终端会关掉再开，接着刚才的对话，用现在的设置。它正在干活，会被打断。'));
      await tester.tap(find.byKey(const Key('host-restart-cancel')));
      await tester.pumpAndSettle();
      expect(link.restarts, isEmpty);
      link.restartReplies.add(const HostActResult(ok: true, resumed: false, note: '没能接上原来的对话，开了新的'));
      await tester.tap(find.byKey(const Key('host-restart')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('host-restart-ok')));
      await pumpUntil(tester, () => find.textContaining('重新上岗了。没能接上原来的对话，开了新的').evaluate().isNotEmpty);
      expect(link.restarts, ['dev1']);
    });

    testWidgets('a 重新上岗 that did not take: 重试 only, which asks again, and it runs it again', (tester) async {
      final link = FakeLink()..restartReplies.add(const HostActResult(ok: false, error: '终端没回来'));
      await show(tester, link);
      await tester.tap(find.byKey(const Key('host-restart')));
      await tester.pumpAndSettle();
      expect(tester.widget<Text>(find.byKey(const Key('host-restart-question'))).data, isNot(contains('会被打断')));
      await tester.tap(find.byKey(const Key('host-restart-ok')));
      await pumpUntil(tester, () => find.text('没生效：终端没回来').evaluate().isNotEmpty);
      expect(find.byKey(const Key('host-act-banner-back')), findsNothing);
      expect(find.byKey(const Key('host-apply-problem')), findsNothing);
      // By now the Host may be back, and at work: 重试 asks first, saying so.
      link.busy = '干活';
      await tester.tap(find.byKey(const Key('host-act-banner-retry')));
      await tester.pumpAndSettle();
      expect(tester.widget<Text>(find.byKey(const Key('host-restart-question'))).data, endsWith('它正在干活，会被打断。'));
      expect(link.restarts, ['dev1']);
      await tester.tap(find.byKey(const Key('host-restart-ok')));
      await pumpUntil(tester, () => find.byKey(const Key('host-act-banner-problem')).evaluate().isEmpty);
      expect(link.restarts, ['dev1', 'dev1']);
    });

    testWidgets('写入 waits while a 重新上岗 runs; a 写入 banner stays through one', (tester) async {
      final link = FakeLink()..actReplies.add({'ok': false, 'act': 'apply', 'error': 'Host 的目录不见了'});
      await show(tester, link);
      await tester.tap(find.byKey(const Key('host-patrol')));
      await tester.pump();
      await writeOnce(tester);
      await pumpUntil(tester, () => find.byKey(const Key('host-apply-back')).evaluate().isNotEmpty);
      await tester.tap(find.byKey(const Key('host-patrol')));
      await tester.pump();
      final gate = link.restartGate = Completer<HostActResult>();
      await tester.tap(find.byKey(const Key('host-restart')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('host-restart-ok')));
      await tester.pump();
      expect(writeButton(tester).onPressed, isNull, reason: 'no 写入 while it runs');
      gate.complete(const HostActResult(ok: true, resumed: true));
      await pumpUntil(tester, () => find.textContaining('重新上岗了').evaluate().isNotEmpty);
      expect(writeButton(tester).onPressed, isNotNull);
      // The 写入's banner, and its 退回上次, are still there.
      expect(find.text('没生效：Host 的目录不见了'), findsOneWidget);
      expect(find.byKey(const Key('host-apply-back')), findsOneWidget);
    });

    testWidgets('not at work: 立即上岗', (tester) async {
      final link = FakeLink()..kind = HostKind.starting;
      await show(tester, link);
      expect(find.byKey(const Key('host-restart')), findsNothing);
      await tester.tap(find.byKey(const Key('host-onboard-now')));
      await pumpUntil(tester, () => find.textContaining('上岗了').evaluate().isNotEmpty);
      expect(link.onboards, ['dev1']);
    });
  });
}

/// One 写入 from the bar, waited out.
  Future<void> writeOnce(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('host-write')));
    await pumpUntil(tester, () => !tester.widget<FilledButton>(find.byKey(const Key('host-write'))).child.toString().contains('写入中'));
  }

/// Pumps frames (without waiting out any clock) until [done]; fails after many.
Future<void> pumpUntil(WidgetTester tester, bool Function() done) async {
  for (var i = 0; i < 200 && !done(); i++) {
    await tester.pump();
  }
  expect(done(), isTrue, reason: 'never came');
}
