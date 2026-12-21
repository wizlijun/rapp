// 畅想家 outside the Host's settings (host roles and maze spec §11): the words of 全景's 项目 block in 自由区, the
// picker (pick, 去掉, another one asked first, a refusal, no center service), the 自由区 row on the phone's 项目经理 page,
// and that 「岗位」's 畅想家 switch reads and writes the same [ProjectPms]. The center service and the shared code are the
// fakes of project_pm_test.dart.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/ui_m/ui_m_words.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/project_pm_page.dart';
import 'package:rapp/project_pm_model.dart';
import 'package:rapp/ui/gardener_pm.dart';
import 'package:rapp/ui/host_settings_page.dart' show HostRolesBlock;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart' show Project;

import '../fakes.dart';
import 'helpers.dart';
import 'project_pm_test.dart' show FakeCenter, FakeLogic, info;

void main() {
  late FakeCenter center;
  late bool useCenter;

  ProjectPms pms() => ProjectPms(
    center: () => useCenter ? center : null,
    whyNot: () => PmBlock.noCenter,
    logic: () => FakeLogic(),
    own: () => '250068177',
  );

  setUp(() {
    center = FakeCenter();
    useCenter = true;
  });

  String plain(InlineSpan s) => switch (s) {
    TextSpan(:final text, :final children) => (text ?? '') + (children ?? const <InlineSpan>[]).map(plain).join(),
    WidgetSpan(:final Text child) => child.data ?? '',
    _ => '',
  };

  String lineWords(WidgetTester tester) => plain(tester.widget<Text>(find.byKey(const Key('gardener-words'))).textSpan!);

  Object? gardenerIn() => ((center.data as Map)['free'] as Map?)?['gardener'];

  Future<void> show(WidgetTester tester, ProjectPms m, Widget child) async {
    tester.view.physicalSize = const Size(900, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(child));
    await tester.runAsync(() => m.refresh());
    await tester.pump();
  }

  Future<void> line(WidgetTester tester, ProjectPms m) => show(tester, m, GardenerLine(pms: m, info: info));

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pumpAndSettle();
  }

  Future<void> open(WidgetTester tester, String key) async {
    await tester.tap(find.byKey(Key(key)));
    await tester.pump();
    await settle(tester);
  }

  test('the block on 全景 in 自由区: who, 设畅想家, or 「—」', () async {
    final m = pms();
    expect(gardenerBlock(m, info, uiMNow).name, '—');
    await m.refresh();
    expect(gardenerBlock(m, info, uiMNow).name, '设畅想家');
    (center.data as Map)['free'] = {'gardener': '250068177'};
    await m.refresh();
    final b = gardenerBlock(m, info, uiMNow);
    expect((b.role, b.name, b.device), ('畅想家', '森·太一', 'Mac-A'));
    expect(b.label(uiMNow, scope: '自由区', sessions: '3 个会话'), '畅想家 森·太一，自由区，3 个会话');
    (center.data as Map)['free'] = {'gardener': '537063009'};
    await m.refresh();
    final off = gardenerBlock(m, info, uiMNow);
    expect((off.name, off.warning(uiMNow), off.said), ('Mac-B', '不在线', '畅想家：Mac-B，没有在岗的 Host，不在线'));
  });

  group('the picker', () {
    testWidgets('with none it offers to set one; picking a device makes it 畅想家', (tester) async {
      final m = pms();
      await line(tester, m);
      expect(lineWords(tester), '还没有畅想家');
      await open(tester, 'gardener-line');
      expect(find.text('自由区的畅想家'), findsOneWidget);
      expect(find.text('选一台设备，它上面的 Host 照看自由区。同一时间只有一位。'), findsOneWidget);
      // The devices of the key, listed as for 项目经理.
      expect(find.text('Mac-A（本机）'), findsOneWidget);
      expect(find.byKey(const Key('pm-option-537063009')), findsOneWidget);
      expect(find.byKey(const Key('pm-option-811111111')), findsOneWidget);
      expect(find.byKey(const Key('pm-clear')), findsNothing, reason: 'nothing to take away yet');
      await tester.tap(find.byKey(const Key('pm-option-250068177')));
      await settle(tester);
      expect(find.byType(AlertDialog), findsNothing);
      expect(gardenerIn(), '250068177');
      expect(m.gardener, '250068177');
      // The projects' managers stay as they were.
      expect(((center.data as Map)['projects'] as Map)['p1'], {'repo': 'git@x:rapp', 'pm': '250068177'});
      expect(lineWords(tester), '畅想家：森·太一 · Mac-A（本机）');
    });

    testWidgets('a device with no Host on duty shows its own name, marked', (tester) async {
      (center.data as Map)['free'] = {'gardener': '537063009'};
      await line(tester, pms());
      expect(lineWords(tester), '畅想家：Mac-B · 没有在岗的 Host · 不在线');
    });

    testWidgets('去掉 removes it', (tester) async {
      (center.data as Map)['free'] = {'gardener': '811111111'};
      final m = pms();
      await line(tester, m);
      expect(lineWords(tester), '畅想家：mini · 没有在岗的 Host');
      await open(tester, 'gardener-line');
      await tester.tap(find.byKey(const Key('pm-clear')));
      await settle(tester);
      expect(find.byType(AlertDialog), findsNothing);
      expect((center.data as Map).containsKey('free'), isFalse);
      expect(m.gardener, isNull);
      expect(lineWords(tester), '还没有畅想家');
    });

    testWidgets('another device in place of the one there is: asked once; 取消 writes nothing', (tester) async {
      (center.data as Map)['free'] = {'gardener': '537063009'};
      final m = pms();
      await line(tester, m);
      await open(tester, 'gardener-line');
      await tester.tap(find.byKey(const Key('pm-option-811111111')));
      await tester.pumpAndSettle();
      expect(find.text('换成 mini 当畅想家？Mac-B 就不再是了。'), findsOneWidget);
      await tester.tap(find.byKey(const Key('quit-cancel')));
      await tester.pumpAndSettle();
      expect(center.writes, isEmpty);
      expect(find.text('自由区的畅想家'), findsOneWidget, reason: 'the picker stays open');
      await tester.tap(find.byKey(const Key('pm-option-811111111')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('quit-ok')));
      await settle(tester);
      expect(find.byType(AlertDialog), findsNothing);
      expect(gardenerIn(), '811111111');
      expect(center.writes, hasLength(1));
    });

    testWidgets('picking the one there is asks nothing', (tester) async {
      (center.data as Map)['free'] = {'gardener': '537063009'};
      await line(tester, pms());
      await open(tester, 'gardener-line');
      await tester.tap(find.byKey(const Key('pm-option-537063009')));
      await settle(tester);
      expect(find.byKey(const Key('quit-dialog')), findsNothing);
      expect(find.byType(AlertDialog), findsNothing);
      expect(gardenerIn(), '537063009');
    });

    testWidgets('a refusal stays in the picker, naming the device, and nothing is written', (tester) async {
      await line(tester, pms());
      await open(tester, 'gardener-line');
      center.keyDevices = {'537063009'};
      await tester.tap(find.byKey(const Key('pm-option-811111111')));
      await settle(tester);
      expect(find.byType(AlertDialog), findsOneWidget);
      expect(find.textContaining('mini 不在这把钥匙下，没设。', findRichText: true), findsOneWidget);
      expect(find.byKey(const Key('pm-option-811111111')), findsNothing);
      expect(center.writes, isEmpty);
    });

    testWidgets('a bad id is said in the picker', (tester) async {
      final m = ProjectPms(
        center: () => center,
        whyNot: () => PmBlock.noCenter,
        logic: () => _BadIdLogic(),
        own: () => '250068177',
      );
      await line(tester, m);
      await open(tester, 'gardener-line');
      await tester.tap(find.byKey(const Key('pm-option-250068177')));
      await settle(tester);
      expect(find.byKey(const Key('pm-error')), findsOneWidget);
      expect(find.textContaining(pmRefusedWords('bad_id'), findRichText: true), findsOneWidget);
      expect(center.writes, isEmpty);
    });

    testWidgets('without a center service it still opens, to say why', (tester) async {
      useCenter = false;
      await line(tester, pms());
      expect(lineWords(tester), '畅想家：没用中心服务');
      await open(tester, 'gardener-line');
      expect(find.byKey(const Key('pm-blocked')), findsOneWidget);
      expect(find.byKey(const Key('pm-clear')), findsNothing);
    });

    testWidgets('in English and Japanese', (tester) async {
      for (final (locale, none, title) in [
        (const Locale('en'), 'No gardener yet', 'Gardener for the free zone'),
        (const Locale('ja'), 'ガーデナーはまだいません', 'フリーゾーンのガーデナー'),
      ]) {
        final m = pms();
        tester.view.physicalSize = const Size(900, 900);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        await tester.pumpWidget(MaterialApp(
          localizationsDelegates: l10nDelegates,
          supportedLocales: supportedLocales,
          locale: locale,
          theme: themeDataFor(RappTheme.matrix),
          home: Scaffold(body: Center(child: GardenerLine(key: ValueKey(locale), pms: m, info: info))),
        ));
        await tester.runAsync(() => m.refresh());
        await tester.pump();
        expect(find.text(none, findRichText: true), findsOneWidget);
        await open(tester, 'gardener-line');
        expect(find.text(title), findsOneWidget);
        await tester.tap(find.byKey(const Key('pm-close')));
        await tester.pumpAndSettle();
      }
    });
  });

  testWidgets('「岗位」\'s 畅想家 switch and the line read and write the same thing', (tester) async {
    final m = pms();
    await show(
      tester,
      m,
      Column(
        children: [
          GardenerLine(pms: m, info: info),
          SizedBox(
            width: 480,
            child: HostRolesBlock(deviceId: '250068177', pms: m, projectNames: const {'p1': 'rapp'}, info: info),
          ),
        ],
      ),
    );
    Switch gardenerSwitch() => tester.widget<Switch>(find.byKey(const Key('host-report-role-gardener')));
    expect(lineWords(tester), '还没有畅想家');
    expect(gardenerSwitch().value, isFalse);
    // On in 「岗位」: the line says who at once.
    await tester.runAsync(() async {
      await tester.tap(find.byKey(const Key('host-report-role-gardener')));
      await Future<void>.delayed(const Duration(milliseconds: 50));
    });
    await tester.pumpAndSettle();
    expect(lineWords(tester), '畅想家：森·太一 · Mac-A（本机）');
    // Another device picked from the line: 「岗位」's switch goes off and says who it is now.
    await open(tester, 'gardener-line');
    await tester.tap(find.byKey(const Key('pm-option-811111111')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('quit-ok')));
    await settle(tester);
    expect(gardenerIn(), '811111111');
    expect(gardenerSwitch().value, isFalse);
    expect(find.byKey(const Key('role-gardener-now')), findsOneWidget);
    expect(lineWords(tester), '畅想家：mini · 没有在岗的 Host');
  });

  group('the phone\'s 项目经理 page', () {
    testWidgets('自由区 comes first, with its 畅想家; a tap opens the same picker', (tester) async {
      (center.data as Map)['free'] = {'gardener': '537063009'};
      final m = pms();
      await show(
        tester,
        m,
        SizedBox(
          width: 390,
          height: 800,
          child: ProjectPmList(
            pms: m,
            projects: [Project('p1', 'rapp'), Project('p2', 'hemory')],
            info: info,
          ),
        ),
      );
      expect(find.text('每个项目归一台设备上的 Host 管，自由区归畅想家照看。点一行换一台，或者去掉。'), findsOneWidget);
      final free = tester.getRect(find.byKey(const Key('pm-page-free-zone')));
      expect(tester.widget<Text>(find.byKey(const Key('pm-page-free-zone'))).data, '自由区');
      expect(free.top, lessThan(tester.getRect(find.byKey(const Key('pm-line-p1'))).top));
      expect(lineWords(tester), '畅想家：Mac-B · 没有在岗的 Host · 不在线');
      await open(tester, 'gardener-line');
      expect(find.text('自由区的畅想家'), findsOneWidget);
      await tester.tap(find.byKey(const Key('pm-clear')));
      await settle(tester);
      expect((center.data as Map).containsKey('free'), isFalse);
      expect(lineWords(tester), '还没有畅想家');
    });

    testWidgets('on the page itself, with no projects yet', (tester) async {
      final tmp = Directory.systemTemp.createTempSync('gardener_pm_test');
      final s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
      addTearDown(() {
        s.dispose();
        tmp.deleteSync(recursive: true);
      });
      tester.view.physicalSize = const Size(390, 844);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(wrap(ProjectPmPage(state: s)));
      await tester.pump();
      expect(find.byKey(const Key('pm-page-free-zone')), findsOneWidget);
      expect(find.byKey(const Key('gardener-line')), findsOneWidget);
      expect(find.byKey(const Key('pm-page-empty')), findsOneWidget);
    });
  });
}

/// The shared rule says the id is no device id.
class _BadIdLogic extends FakeLogic {
  @override
  Future<({Object? data, String? refused})> changeGardener(
    Object? data, {
    required String? device,
    String? own,
    required Iterable<String> known,
  }) async => (data: null, refused: 'bad_id');
}
