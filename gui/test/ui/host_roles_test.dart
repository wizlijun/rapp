// Host settings 「岗位」 (host roles and maze spec §11): 「职责」 (project manager, gardener) written to the center
// service at once, after a question where one is due; 「迷宫」 (quota, nap, dream window) in the page's draft; the status
// line from `host_get.maze`; the band's tags.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/project_pm_model.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/step_slider.dart';
import 'package:rapp/ui/tokens.dart';

import 'host_settings_page_test.dart' show FakeLink, hostConfig, show, tab, writeButton;
import 'project_pm_test.dart' show FakeCenter, FakeLogic;

const me = '250068177';

PmDevice info(String id) => switch (id) {
  '250068177' => const PmDevice(id: '250068177', name: 'Mac-A', host: '森·太一', online: true, here: true),
  '537063009' => const PmDevice(id: '537063009', name: 'MacBook', host: 'Taichi Mori', online: true),
  _ => PmDevice(id: id, name: id, online: false),
};

const names = {'p1': 'rapp', 'p2': 'hemory'};

const mazeOk = {
  'phase': 'standby',
  'awake': null,
  'checks': {'headroom': 72, 'sub_left': 41.0, 'quota_left': true, 'busy_terms': 3},
  'budget': {'daily': 24800000, 'share': 30, 'maze': 7440000, 'used': 1200000},
  'sleep': {'asleep': '01:10', 'wake': '08:40'},
  'center': true,
};

void main() {
  late FakeCenter center;

  ProjectPms pms() => ProjectPms(center: () => center, whyNot: () => PmBlock.noCenter, logic: () => FakeLogic(), own: () => me);

  HostSettingsDraft draft() => HostSettingsDraft({'dir': '/h', 'start': ['claude'], 'name': 'Host', 'patrol': true}, 3, hostConfig(), 'r1');

  setUp(() {
    center = FakeCenter()
      ..data = {
        'v': 1,
        'projects': {
          'p1': {'pm': '537063009'},
          'p2': <String, Object?>{},
        },
      };
  });

  Future<void> pump(WidgetTester tester, Widget child, {Locale? locale}) async {
    tester.view.physicalSize = const Size(900, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(MaterialApp(
      localizationsDelegates: locale == null ? null : l10nDelegates,
      supportedLocales: locale == null ? const [Locale('en', 'US')] : supportedLocales,
      locale: locale,
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(body: SingleChildScrollView(child: SizedBox(width: 480, child: child))),
    ));
    await tester.pump();
  }

  Future<ProjectPms> roles(WidgetTester tester) async {
    final m = pms();
    await tester.runAsync(m.refresh);
    await pump(tester, HostRolesBlock(deviceId: me, pms: m, projectNames: names, info: info));
    await tester.pump();
    return m;
  }

  Future<void> tapRun(WidgetTester tester, Finder f) async {
    await tester.tap(f);
    await tester.pumpAndSettle();
  }

  Switch switchOf(WidgetTester tester, String id) => tester.widget<Switch>(find.byKey(Key('host-report-$id')));

  testWidgets('plain host shows the maze greyed with the note', (tester) async {
    await pump(tester, HostMazeBlock(d: draft(), maze: mazeOk, hasRole: false));
    expect(find.text('担任项目经理或畅想家后才能进迷宫'), findsOneWidget);
    expect(tester.widget<StepSlider>(find.byType(StepSlider)).onChanged, isNull);
    expect(switchOf(tester, 'maze-nap').onChanged, isNull);
    expect(find.byKey(const Key('maze-status')), findsNothing, reason: 'a plain Host has no status line');
    // The whole block greyed: a switch with no onChanged still looks on in some themes.
    final o = tester.widget<Opacity>(find.ancestor(of: find.byType(StepSlider), matching: find.byKey(const Key('maze-controls'))));
    expect(o.opacity, lessThan(1));
  });

  testWidgets('pm switch opens the project picker; none picked stays off', (tester) async {
    final m = await roles(tester);
    expect(switchOf(tester, 'role-pm').value, isFalse);
    expect(find.text('没有管的项目'), findsOneWidget);
    await tapRun(tester, find.byKey(const Key('host-report-role-pm')));
    expect(find.byKey(const Key('role-pm-pick-p1')), findsOneWidget);
    expect(find.byKey(const Key('role-pm-pick-p2')), findsOneWidget);
    await tester.runAsync(() async {
      await tester.tap(find.byKey(const Key('role-pm-pick-ok')));
      await Future<void>.delayed(const Duration(milliseconds: 50));
    });
    await tester.pumpAndSettle();
    expect(center.writes, isEmpty);
    expect(switchOf(tester, 'role-pm').value, isFalse);
    // Again, and pick hemory.
    await tapRun(tester, find.byKey(const Key('host-report-role-pm')));
    await tapRun(tester, find.byKey(const Key('role-pm-pick-p2')));
    await tester.runAsync(() async {
      await tester.tap(find.byKey(const Key('role-pm-pick-ok')));
      await Future<void>.delayed(const Duration(milliseconds: 50));
    });
    await tester.pumpAndSettle();
    expect(m.pmOf('p2'), me);
    expect(m.pmOf('p1'), '537063009', reason: 'not picked: left with its manager');
    expect(switchOf(tester, 'role-pm').value, isTrue);
    expect(find.text('hemory'), findsOneWidget);
  });

  testWidgets('turning pm off confirms and clears all its projects', (tester) async {
    center.data = {
      'v': 1,
      'projects': {
        'p1': {'pm': me},
        'p2': {'pm': me},
      },
    };
    final m = await roles(tester);
    expect(switchOf(tester, 'role-pm').value, isTrue);
    await tapRun(tester, find.byKey(const Key('host-report-role-pm')));
    expect(find.text('不再当项目经理？它管的 2 个项目都会去掉。'), findsOneWidget);
    await tester.runAsync(() async {
      await tester.tap(find.byKey(const Key('quit-ok')));
      await Future<void>.delayed(const Duration(milliseconds: 50));
    });
    await tester.pumpAndSettle();
    expect(center.writes, hasLength(2), reason: 'one set(p, null) a project');
    expect(m.projectsOf(me), isEmpty);
    expect(switchOf(tester, 'role-pm').value, isFalse);
  });

  testWidgets('gardener elsewhere says who and confirms the switch', (tester) async {
    (center.data as Map)['free'] = {'gardener': '537063009'};
    final m = await roles(tester);
    expect(find.text('现在是 Taichi Mori · MacBook，打开就换成这一台'), findsOneWidget);
    expect(switchOf(tester, 'role-gardener').value, isFalse);
    await tapRun(tester, find.byKey(const Key('host-report-role-gardener')));
    expect(find.text('换成这一台当畅想家？Taichi Mori · MacBook 就不再是了。'), findsOneWidget);
    await tester.runAsync(() async {
      await tester.tap(find.byKey(const Key('quit-ok')));
      await Future<void>.delayed(const Duration(milliseconds: 50));
    });
    await tester.pumpAndSettle();
    expect(m.gardener, me);
    expect(switchOf(tester, 'role-gardener').value, isTrue);
    expect(find.textContaining('现在是'), findsNothing);
  });

  testWidgets('the center service not there: its words, the switches off', (tester) async {
    final m = ProjectPms(center: () => null, whyNot: () => PmBlock.noCenter, logic: () => FakeLogic(), own: () => me);
    await tester.runAsync(m.refresh);
    await pump(tester, HostRolesBlock(deviceId: me, pms: m, projectNames: names, info: info));
    expect(find.text(pmBlockWords(PmBlock.noCenter)), findsOneWidget);
    expect(switchOf(tester, 'role-pm').onChanged, isNull);
    expect(switchOf(tester, 'role-gardener').onChanged, isNull);
  });

  testWidgets('quota slider has five stops and snaps', (tester) async {
    final d = draft();
    await pump(tester, ListenableBuilder(listenable: d, builder: (_, _) => HostMazeBlock(d: d, maze: mazeOk, hasRole: true)));
    final s = tester.widget<StepSlider>(find.byType(StepSlider));
    expect(s.word, '日预算 30%');
    expect(s.index, 4);
    expect(mazeStops.words, ['关', '日预算 5%', '日预算 10%', '日预算 20%', '日预算 30%']);
    // A tap at the start of the track: the first stop, 关.
    final r = tester.getRect(find.byType(StepSlider));
    await tester.tapAt(Offset(r.left + s.labelWidth + 10, r.center.dy));
    await tester.pump();
    expect(d.mazeShareIndex, 0);
    expect(tester.widget<StepSlider>(find.byType(StepSlider)).word, '关');
    expect(d.pending().hostSet!['set']['maze']['share'], 0);
  });

  /// Picks [value] (two digits) in the dream dialog's menu [key] (maze-dream-start-h, …-m, maze-dream-end-h, …-m).
  Future<void> choose(WidgetTester tester, String key, String value) async {
    await tester.tap(find.byKey(Key(key)));
    await tester.pumpAndSettle();
    final item = find.byKey(Key('$key-$value'));
    await tester.ensureVisible(item);
    await tester.pumpAndSettle();
    await tester.tap(item);
    await tester.pumpAndSettle();
  }

  String shown(WidgetTester tester, String key) =>
      tester.widget<Text>(find.descendant(of: find.byKey(Key(key)), matching: find.byType(Text))).data!;

  TextButton okButton(WidgetTester tester) => tester.widget<TextButton>(find.byKey(const Key('maze-dream-ok')));

  String lengthLine(WidgetTester tester) => tester.widget<Text>(find.byKey(const Key('maze-dream-length'))).data!;

  testWidgets('nap and the dream window go in the draft', (tester) async {
    final d = draft();
    await pump(tester, ListenableBuilder(listenable: d, builder: (_, _) => HostMazeBlock(d: d, maze: mazeOk, hasRole: true)));
    expect(find.text('空闲 20 分钟后'), findsOneWidget);
    expect(find.text('梦境时段 22:00–10:00 · 自动'), findsOneWidget);
    await tapRun(tester, find.byKey(const Key('host-report-maze-nap')));
    expect(d.napOn, isFalse);
    await tapRun(tester, find.byKey(const Key('host-row-maze-dream')));
    // No typing: an hour and a minute menu for each end.
    expect(find.byType(TextField), findsNothing);
    await choose(tester, 'maze-dream-start-h', '23');
    await choose(tester, 'maze-dream-start-m', '30');
    await choose(tester, 'maze-dream-end-h', '07');
    await tester.tap(find.byKey(const Key('maze-dream-adapt')));
    await tester.pump();
    await tapRun(tester, find.byKey(const Key('maze-dream-ok')));
    expect(d.dream, (start: '23:30', end: '07:00', adapt: false));
    expect(find.text('梦境时段 23:30–07:00'), findsOneWidget);
    expect(d.changes, 2, reason: 'the nap switch, and the dream window once');
  });

  testWidgets('picking 9 o\'clock gives "09:00": two digits', (tester) async {
    final d = draft();
    await pump(tester, HostMazeBlock(d: d, maze: mazeOk, hasRole: true));
    await tapRun(tester, find.byKey(const Key('host-row-maze-dream')));
    // The hours read 00–23, the minutes the quarter hours.
    await tester.tap(find.byKey(const Key('maze-dream-start-h')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('maze-dream-start-h-00')), findsOneWidget);
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('maze-dream-start-m')));
    await tester.pumpAndSettle();
    for (final m in ['00', '15', '30', '45']) {
      expect(find.byKey(Key('maze-dream-start-m-$m')), findsOneWidget);
    }
    expect(find.byKey(const Key('maze-dream-start-m-10')), findsNothing);
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();
    await choose(tester, 'maze-dream-start-h', '09');
    expect(shown(tester, 'maze-dream-start-h'), '09');
    expect(lengthLine(tester), '共 1 小时');
    await tapRun(tester, find.byKey(const Key('maze-dream-ok')));
    expect(d.dream, (start: '09:00', end: '10:00', adapt: true));
  });

  testWidgets('a minute off the quarter hours is shown as it is and kept', (tester) async {
    final d = draft()..dream = (start: '02:59', end: '07:00', adapt: false);
    await pump(tester, HostMazeBlock(d: d, maze: mazeOk, hasRole: true));
    await tapRun(tester, find.byKey(const Key('host-row-maze-dream')));
    expect(shown(tester, 'maze-dream-start-h'), '02');
    expect(shown(tester, 'maze-dream-start-m'), '59');
    expect(lengthLine(tester), '共 4 小时 1 分');
    // It is in its menu with the quarter hours; the end's menu has only those.
    await tester.tap(find.byKey(const Key('maze-dream-start-m')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('maze-dream-start-m-59')), findsOneWidget);
    expect(find.byKey(const Key('maze-dream-start-m-45')), findsOneWidget);
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('maze-dream-end-m')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('maze-dream-end-m-59')), findsNothing);
    await tester.tapAt(Offset.zero);
    await tester.pumpAndSettle();
    // 确定 with nothing changed: still 02:59.
    await tapRun(tester, find.byKey(const Key('maze-dream-ok')));
    expect(d.dream, (start: '02:59', end: '07:00', adapt: false));
  });

  testWidgets('start and end the same: 确定 is grey and the line says why', (tester) async {
    final d = draft();
    await pump(tester, HostMazeBlock(d: d, maze: mazeOk, hasRole: true));
    await tapRun(tester, find.byKey(const Key('host-row-maze-dream')));
    expect(okButton(tester).onPressed, isNotNull);
    await choose(tester, 'maze-dream-start-h', '10');
    expect(okButton(tester).onPressed, isNull);
    expect(lengthLine(tester), '开始和结束不能一样');
    await choose(tester, 'maze-dream-start-m', '15');
    expect(okButton(tester).onPressed, isNotNull);
    expect(lengthLine(tester), '跨夜，共 23 小时 45 分');
  });

  testWidgets('how long the window is: overnight, and within a day', (tester) async {
    final d = draft();
    await pump(tester, HostMazeBlock(d: d, maze: mazeOk, hasRole: true));
    await tapRun(tester, find.byKey(const Key('host-row-maze-dream')));
    expect(lengthLine(tester), '跨夜，共 12 小时');
    await choose(tester, 'maze-dream-start-h', '09');
    await choose(tester, 'maze-dream-end-h', '13');
    await choose(tester, 'maze-dream-end-m', '15');
    expect(lengthLine(tester), '共 4 小时 15 分');
    await choose(tester, 'maze-dream-start-m', '30');
    await choose(tester, 'maze-dream-end-h', '09');
    await choose(tester, 'maze-dream-end-m', '45');
    expect(lengthLine(tester), '共 15 分钟');
  });

  testWidgets('the dream dialog in English and Japanese', (tester) async {
    for (final (locale, line, hour) in [
      (const Locale('en'), 'Overnight, 12 hours in all', 'Hour'),
      (const Locale('ja'), '日をまたいで合計 12 時間', '時'),
    ]) {
      await pump(tester, HostMazeBlock(key: ValueKey(locale), d: draft(), maze: mazeOk, hasRole: true), locale: locale);
      await tapRun(tester, find.byKey(const Key('host-row-maze-dream')));
      expect(lengthLine(tester), line);
      expect(find.text(hour), findsNWidgets(2));
      await tapRun(tester, find.byKey(const Key('maze-dream-cancel')));
    }
  });

  testWidgets('status line shows awake reason or can-enter', (tester) async {
    await pump(tester, HostMazeBlock(d: draft(), maze: {...mazeOk, 'awake': {'say': '3 个终端在干活', 'code': 'maze_awake_terms', 'args': {'n': 3}}}, hasRole: true));
    expect(find.text('现在醒着：3 个终端在干活'), findsOneWidget);
    await pump(tester, HostMazeBlock(d: draft(), maze: mazeOk, hasRole: true));
    expect(find.text('现在可以进迷宫'), findsOneWidget);
    // Opened: the three numbers, tonight's tokens, the 14 days.
    await tapRun(tester, find.byKey(const Key('maze-status')));
    expect(find.text('余力 72 · 订阅余量 41% · 在干活的终端 3'), findsOneWidget);
    expect(find.text('今晚约 7.4M token（上周日均 24.8M × 30%）'), findsOneWidget);
    expect(find.text('近 14 天你大约 01:10 睡、08:40 起'), findsOneWidget);
    await pump(tester, HostMazeBlock(d: draft(), maze: {...mazeOk, 'phase': 'dream'}, hasRole: true));
    expect(find.text('正在梦境里'), findsOneWidget);
    await pump(tester, HostMazeBlock(d: draft(), hasRole: true));
    expect(find.byKey(const Key('maze-status')), findsNothing, reason: 'an older service says nothing of the maze');
    // A code from a newer service: what it said.
    await pump(tester, HostMazeBlock(d: draft(), maze: {...mazeOk, 'awake': {'say': '机器人在动', 'code': 'maze_awake_robot'}}, hasRole: true));
    expect(find.text('现在醒着：机器人在动'), findsOneWidget);
  });

  testWidgets('in English', (tester) async {
    await pump(tester, HostMazeBlock(d: draft(), maze: {...mazeOk, 'awake': {'say': '3 个终端在干活', 'code': 'maze_awake_terms', 'args': {'n': 3}}}, hasRole: true),
        locale: const Locale('en'));
    expect(find.text('Awake now: 3 terminals are working'), findsOneWidget);
    expect(find.text('The Maze'), findsOneWidget);
    expect(find.text('30% of daily budget'), findsOneWidget);
    final m = pms();
    await tester.runAsync(m.refresh);
    await pump(tester, HostRolesBlock(deviceId: me, pms: m, projectNames: names, info: info), locale: const Locale('en'));
    expect(find.text('Roles'), findsOneWidget);
    expect(find.text('Gardener'), findsOneWidget);
  });


  group('第二轮 (Host 验收 12-20)', () {
    testWidgets('no gardener: turning it on asks nothing', (tester) async {
      final m = await roles(tester);
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('host-report-role-gardener')));
        await Future<void>.delayed(const Duration(milliseconds: 50));
      });
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('quit-dialog')), findsNothing);
      expect(m.gardener, me);
    });

    testWidgets('projects the picker does not show keep their manager; only changes are written', (tester) async {
      center.data = {
        'v': 1,
        'projects': {
          'p1': {'pm': '537063009'},
          'p2': <String, Object?>{},
          'p9': {'pm': me},
        },
      };
      final m = await roles(tester);
      await tapRun(tester, find.byKey(const Key('host-row-role-pm-projects')));
      expect(find.byKey(const Key('role-pm-pick-p9')), findsNothing, reason: 'p9 has no name: a deleted project');
      await tapRun(tester, find.byKey(const Key('role-pm-pick-p2')));
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('role-pm-pick-ok')));
        await Future<void>.delayed(const Duration(milliseconds: 50));
      });
      await tester.pumpAndSettle();
      expect(m.pmOf('p9'), me);
      expect(m.pmOf('p2'), me);
      expect(center.writes, hasLength(1), reason: 'only p2 changed');
    });

    testWidgets('taking another Host\'s project asks first, naming whose', (tester) async {
      final m = await roles(tester);
      Future<void> pickP1() async {
        await tapRun(tester, find.byKey(const Key('host-report-role-pm')));
        await tapRun(tester, find.byKey(const Key('role-pm-pick-p1')));
        await tapRun(tester, find.byKey(const Key('role-pm-pick-ok')));
      }

      await pickP1();
      expect(find.text('这些项目会换成这台管：rapp（Taichi Mori · MacBook）'), findsOneWidget);
      await tapRun(tester, find.byKey(const Key('quit-cancel')));
      expect(center.writes, isEmpty);
      expect(m.pmOf('p1'), '537063009');
      expect(switchOf(tester, 'role-pm').value, isFalse);
      await pickP1();
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('quit-ok')));
        await Future<void>.delayed(const Duration(milliseconds: 50));
      });
      await tester.pumpAndSettle();
      expect(m.pmOf('p1'), me);
    });

    testWidgets('no projects at all: no empty picker, it says so, the switch stays off', (tester) async {
      center.data = {'v': 1, 'projects': <String, Object?>{}};
      final m = pms();
      await tester.runAsync(m.refresh);
      await pump(tester, HostRolesBlock(deviceId: me, pms: m, projectNames: const {}, info: info));
      expect(find.text('还没有项目'), findsOneWidget);
      await tapRun(tester, find.byKey(const Key('host-report-role-pm')));
      expect(find.byKey(const Key('role-pm-pick-ok')), findsNothing);
      expect(switchOf(tester, 'role-pm').value, isFalse);
      expect(center.writes, isEmpty);
    });

    testWidgets('details: what is left of today\'s quota, when the service says', (tester) async {
      await pump(tester, HostMazeBlock(d: draft(), maze: mazeOk, hasRole: true));
      await tapRun(tester, find.byKey(const Key('maze-status')));
      expect(find.text('今天的额度还剩约 6.2M token（已用 1.2M）'), findsOneWidget);
      await pump(tester, HostMazeBlock(key: const ValueKey('no-left'), d: draft(), maze: {
        ...mazeOk,
        'checks': {'headroom': 72, 'sub_left': 41.0, 'busy_terms': 3},
        'budget': {'daily': 24800000, 'share': 30, 'maze': 7440000},
      }, hasRole: true));
      await tapRun(tester, find.byKey(const Key('maze-status')));
      expect(find.textContaining('今天的额度'), findsNothing, reason: 'neither quota_left nor used: no line');
      await pump(tester, HostMazeBlock(key: const ValueKey('used-up'), d: draft(), maze: {
        ...mazeOk,
        'checks': {'headroom': 72, 'sub_left': 41.0, 'quota_left': false, 'busy_terms': 3},
        'budget': {'daily': 24800000, 'share': 30, 'maze': 7440000},
      }, hasRole: true));
      await tapRun(tester, find.byKey(const Key('maze-status')));
      expect(find.text('今天的额度用完了'), findsOneWidget);
    });

    testWidgets('a daytime nap: 「这一份额度约」, not 「今晚约」', (tester) async {
      await pump(tester, HostMazeBlock(d: draft(), maze: {...mazeOk, 'phase': 'nap'}, hasRole: true));
      await tapRun(tester, find.byKey(const Key('maze-status')));
      expect(find.text('这一份额度约 7.4M token（上周日均 24.8M × 30%）'), findsOneWidget);
      expect(find.textContaining('今晚约'), findsNothing);
      // A new block (its own key): the one before kept its details open.
      await pump(tester, HostMazeBlock(key: const ValueKey('dream'), d: draft(), maze: {...mazeOk, 'phase': 'dream'}, hasRole: true));
      await tapRun(tester, find.byKey(const Key('maze-status')));
      expect(find.text('今晚约 7.4M token（上周日均 24.8M × 30%）'), findsOneWidget);
    });
  });

  group('the page', () {
    FakeLink linkWith(ProjectPms m) => FakeLink()
      ..roles = HostRoles(pms: m, projectNames: () => names, info: info)
      ..extra = {'maze': mazeOk};

    testWidgets('portrait stacks roles above maze; landscape puts them side by side', (tester) async {
      final m = pms();
      await tester.runAsync(m.refresh);
      await show(tester, linkWith(m), size: const Size(834, 1194));
      await tester.tap(tab('岗位'));
      await tester.pumpAndSettle();
      final roles = tester.getTopLeft(find.byKey(const Key('host-roles')));
      final maze = tester.getTopLeft(find.byKey(const Key('host-maze')));
      expect(roles.dy, lessThan(maze.dy));
      expect(roles.dx, maze.dx);
      await show(tester, linkWith(m), size: const Size(1194, 834));
      await tester.tap(tab('岗位'));
      await tester.pumpAndSettle();
      expect(tester.getTopLeft(find.byKey(const Key('host-roles'))).dy, tester.getTopLeft(find.byKey(const Key('host-maze'))).dy);
      expect(tester.takeException(), isNull);
    });

    testWidgets('a maze change counts on 写入 with the rest', (tester) async {
      final m = pms();
      await tester.runAsync(m.refresh);
      final link = linkWith(m);
      await show(tester, link, size: const Size(1194, 834));
      await tester.tap(tab('岗位'));
      await tester.pumpAndSettle();
      expect(find.text('担任项目经理或畅想家后才能进迷宫'), findsOneWidget, reason: 'dev1 has no role yet');
    });

    testWidgets('band shows 项目经理 and 畅想家 tags', (tester) async {
      center.data = {
        'v': 1,
        'projects': {
          'p1': {'pm': 'dev1'},
        },
        'free': {'gardener': 'dev1'},
      };
      final m = pms();
      await tester.runAsync(m.refresh);
      await show(tester, linkWith(m));
      expect(find.byKey(const Key('host-tag-pm')), findsOneWidget);
      expect(find.byKey(const Key('host-tag-gardener')), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('host-tag-pm')), matching: find.text('项目经理')), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('host-tag-gardener')), matching: find.text('畅想家')), findsOneWidget);
    });

    testWidgets('an older service says nothing of the maze: greyed, and why', (tester) async {
      center.data = {
        'v': 1,
        'projects': {
          'p1': {'pm': 'dev1'},
        },
      };
      final m = pms();
      await tester.runAsync(m.refresh);
      final link = linkWith(m)..extra = {};
      await show(tester, link);
      await tester.tap(tab('岗位'));
      await tester.pumpAndSettle();
      expect(tester.widget<StepSlider>(find.descendant(of: find.byKey(const Key('host-maze')), matching: find.byType(StepSlider))).onChanged, isNull);
      expect(tester.widget<Text>(find.byKey(const Key('maze-locked'))).data, hostOldText);
    });

    testWidgets('the center service unreachable: the maze says so, not that there is no role', (tester) async {
      center.down = true;
      final m = pms();
      await tester.runAsync(m.refresh);
      await show(tester, linkWith(m));
      await tester.tap(tab('岗位'));
      await tester.pumpAndSettle();
      expect(tester.widget<Text>(find.byKey(const Key('maze-locked'))).data, pmBlockWords(PmBlock.unreachable));
    });

    testWidgets('roles are written at once, not counted in 写入', (tester) async {
      center.keyDevices = {...center.keyDevices, 'dev1'};
      final m = pms();
      await tester.runAsync(m.refresh);
      await show(tester, linkWith(m));
      await tester.tap(tab('岗位'));
      await tester.pumpAndSettle();
      await tester.runAsync(() async {
        await tester.tap(find.byKey(const Key('host-report-role-gardener')));
        await Future<void>.delayed(const Duration(milliseconds: 50));
      });
      await tester.pumpAndSettle();
      expect(m.gardener, 'dev1');
      expect((center.data as Map)['free'], {'gardener': 'dev1'});
      expect(writeButton(tester).onPressed, isNull, reason: 'nothing waits for 写入');
    });

    testWidgets('no roles from the app: no tags, no roles row', (tester) async {
      await show(tester, FakeLink());
      expect(find.byKey(const Key('host-tag-pm')), findsNothing);
      await tester.tap(tab('岗位'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('host-roles')), findsNothing);
    });
  });
}
