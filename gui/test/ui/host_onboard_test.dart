import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_presence.dart' show HostKind;
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/host_onboard.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/step_slider.dart';
import 'package:rapp/ui/tokens.dart';

/// host_get / host_init / host_set of device dev1 as the onboarding asks them.
class OnboardLink implements HostSettingsLink {
  @override
  String oldWho(String deviceId) => '「mini」';
  @override
  HostRoles? get roles => null;
  Map<String, dynamic>? config;
  String dir = '/Users/x/rapp/agent/dev1';
  List<String> harnesses = ['claude', 'codex'];

  /// A device from before the table of AI tools.
  bool noTable = false;
  String? owed;

  /// What each host_init answers, in turn; the last one again after that.
  List<Map<String, dynamic>> answers = [
    {
      'ok': true,
      'steps': [
        for (final s in ['dir', 'config', 'docs', 'skills', 'component']) {'step': s, 'ok': true},
      ],
    },
  ];
  final inits = <Map>[];
  final hostSets = <Map>[];

  @override
  Future<Map<String, dynamic>> hostCron(String deviceId, Map body) async => {'ok': true, 'rev': null, 'jobs': []};
  @override
  Future<String?> approveHostCron(String deviceId, String job, String sig) async => null;
  @override
  Future<Map<String, dynamic>> hostAct(String deviceId, Map body) async => {'ok': true, 'act': body['act']};
  @override
  Future<HostActResult?> onboardHost(String deviceId) async => const HostActResult(ok: true);
  @override
  Future<HostActResult?> restartHost(String deviceId) async => const HostActResult(ok: true);
  @override
  HostKind? hostKind(String deviceId) => null;
  @override
  String? hostBusy(String deviceId) => null;
  @override
  ComponentsSource? componentsOf(String deviceId) => null;
  @override
  String deviceName(String deviceId) => 'mini';
  @override
  Future<Map<String, dynamic>> hostGet(String deviceId) async => {
        'dir': dir,
        'config': config,
        'rev': config == null ? null : 'r1',
        'harnesses': harnesses,
        if (!noTable) 'tools': [
          for (final t in [
          {'program': 'claude', 'name': 'Claude Code', 'skills': '.claude/skills', 'found': true},
          {'program': 'codex', 'name': 'Codex', 'skills': 'AGENTS.md', 'found': true},
          {'program': 'opencode', 'name': 'OpenCode', 'skills': 'AGENTS.md', 'found': false},
          {'program': 'agy', 'name': 'Antigravity', 'skills': '.agents/skills', 'found': false},
        ]) {...t, 'found': harnesses.contains(t['program'])},
        ],
      };
  @override
  Future<Map<String, dynamic>> hostSet(String deviceId, Map body) async {
    hostSets.add(body);
    if (setError != null) throw setError!;
    return {'rev': 'r2'};
  }

  @override
  Future<Map<String, dynamic>> hostInit(String deviceId, Map body) async {
    inits.add(body);
    final a = answers[(inits.length - 1).clamp(0, answers.length - 1)];
    // A Host put to work has a rapp-host.json as round::init writes it.
    if (a['ok'] != false) config = {'version': 1, 'every_minutes': 15, 'profile': {'name': body['name']}};
    return a;
  }

  @override
  void callEveryHost(String call, {String? except}) {}
  Uint8List? picked;
  Object? setError;
  @override
  bool get canPickAvatar => picked != null;
  @override
  Future<Uint8List?> pickAvatar() async => picked;
  @override
  String? get lastCall => owed;

  /// The phone shell is on.
  bool phone = false;
  @override
  bool get phoneForm => phone;

  /// The calls the owner set, as the synced pref was told them.
  final noted = <String>[];
  @override
  void noteCall(String call) => noted.add(call);
  @override
  Future<T> waitFor<T>(String what, Future<T> Function() f, {String? detail}) => f();
}

String today() {
  final d = DateTime.now();
  String two(int n) => n.toString().padLeft(2, '0');
  return '${d.year}-${two(d.month)}-${two(d.day)}';
}

/// Opens the onboarding for dev1 from a button; what it answered lands in [result].
Future<Completer<bool>> open(WidgetTester tester, OnboardLink link,
    {Size size = const Size(1194, 834), String? call = '峻哥'}) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  final profiles = HostProfiles((id, tag) async => {'name': 'Taichi', 'call': ?call});
  // Another device's Host was looked at already.
  await profiles.load('dev2');
  final result = Completer<bool>();
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(RappTheme.avatar, textSize: 15, platform: TargetPlatform.iOS),
    builder: (_, child) => HostProfilesScope(profiles: profiles, child: HostSettingsScope(link: link, child: child!)),
    home: Builder(
      builder: (context) => Scaffold(
        body: TextButton(onPressed: () => openHostOnboard(context, 'dev1').then(result.complete), child: const Text('open')),
      ),
    ),
  ));
  await tester.tap(find.text('open'));
  await tester.pumpAndSettle();
  return result;
}

String fieldText(WidgetTester tester, String key) => tester.widget<TextField>(find.byKey(Key(key))).controller!.text;

ButtonStyleButton button(WidgetTester tester, String key) => tester.widget<ButtonStyleButton>(find.byKey(Key(key)));

Future<void> next(WidgetTester tester) async {
  await tester.tap(find.byKey(const Key('onboard-next')));
  await tester.pumpAndSettle();
}

/// No overflow, nothing to scroll.
void expectFits(WidgetTester tester, String what, {bool scroll = false}) {
  expect(tester.takeException(), isNull, reason: what);
  if (scroll) return;
  for (final s in tester.stateList<ScrollableState>(find.byType(Scrollable))) {
    expect(s.position.maxScrollExtent, 0, reason: what);
  }
}

void main() {
  testWidgets('defaults_filled', (tester) async {
    final link = OnboardLink()
      ..dir = '/Volumes/work/host'
      ..config = {'version': 1, 'every_minutes': 15};
    await open(tester, link);
    // A dialog on a wide screen.
    expect(find.byType(Dialog), findsOneWidget);
    expect(find.text('它叫什么'), findsWidgets);
    expect(fieldText(tester, 'onboard-name'), 'Host');
    expect(fieldText(tester, 'onboard-call'), '峻哥');
    await next(tester);
    expect(fieldText(tester, 'onboard-dir'), '/Volumes/work/host');
    expect(tester.widget<ChoiceChip>(find.byKey(const Key('onboard-tool-claude'))).selected, isTrue);
    expect(tester.widget<StepSlider>(find.byType(StepSlider)).index, 2);
    expect(find.text('15 分钟一轮'), findsOneWidget);
    await next(tester);
    expect(fieldText(tester, 'onboard-since'), today());
    expect(find.text('第 1 版'), findsOneWidget);
    expect(find.text(onboardDoesText), findsOneWidget);
    expect(find.text('上岗 ›'), findsOneWidget);
  });

  testWidgets('a call not told every Host yet comes before the profiles', (tester) async {
    await open(tester, OnboardLink()..owed = '老板');
    expect(fieldText(tester, 'onboard-call'), '老板');
  });

  testWidgets('no call anywhere: empty, the Host says 东家', (tester) async {
    await open(tester, OnboardLink(), call: null);
    expect(fieldText(tester, 'onboard-call'), '');
    expect(find.text('空着就叫你东家'), findsOneWidget);
  });

  testWidgets('no_harness_blocks_next', (tester) async {
    final link = OnboardLink()..harnesses = [];
    await open(tester, link);
    await next(tester);
    expect(find.text(noHarnessText), findsOneWidget);
    expect(button(tester, 'onboard-next').onPressed, isNull);
    // 其他…: a program the user names; its skills go into AGENTS.md.
    await tester.tap(find.byKey(const Key('onboard-tool-other')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('host-ask-field')), 'x y');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(find.text(hostProgramText), findsOneWidget);
    expect(button(tester, 'onboard-next').onPressed, isNull);
    await tester.tap(find.byKey(const Key('onboard-tool-other')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('host-ask-field')), 'qwen');
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(tester.widget<ChoiceChip>(find.byKey(const Key('onboard-tool-qwen'))).selected, isTrue);
    expect(find.text(hostAgentsMdText), findsOneWidget);
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(link.inits.single['harness'], 'qwen');
  });

  testWidgets('a device from before the table: its programs, no 其他…', (tester) async {
    await open(tester, OnboardLink()..noTable = true);
    await next(tester);
    expect(find.byKey(const Key('onboard-tool-other')), findsNothing);
    expect(find.byKey(const Key('onboard-tool-codex')), findsOneWidget);
  });

  testWidgets('the table names the tools, in its order', (tester) async {
    await open(tester, OnboardLink()..harnesses = ['agy', 'claude']);
    await next(tester);
    final chips = tester.widgetList<ChoiceChip>(find.byType(ChoiceChip)).map((c) => (c.label as Text).data).toList();
    expect(chips, ['Claude Code', 'Antigravity', '其他…']);
    expect(find.text(hostAgentsMdText), findsNothing);
  });

  testWidgets('a name is needed for the next step', (tester) async {
    await open(tester, OnboardLink());
    await tester.enterText(find.byKey(const Key('onboard-name')), '  ');
    await tester.pump();
    expect(button(tester, 'onboard-next').onPressed, isNull);
  });

  testWidgets('init_body_and_steps_shown', (tester) async {
    final link = OnboardLink()
      ..answers = [
        {
          'steps': [
            {'step': 'dir', 'ok': true},
            {'step': 'config', 'ok': true, 'note': '已有档案，没改'},
            {'step': 'docs', 'ok': true},
            {'step': 'skills', 'ok': false, 'why': '装不上：没有权限'},
          ],
        },
        {
          'steps': [
            for (final s in ['dir', 'config', 'docs', 'skills', 'component']) {'step': s, 'ok': true},
          ],
        },
      ];
    final result = await open(tester, link);
    await next(tester);
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(link.inits.single, {
      'dir': '/Users/x/rapp/agent/dev1',
      'harness': 'claude',
      'name': 'Host',
      'since': today(),
      'call': '峻哥',
      'note': '',
    });
    // Not at work yet: the call is not kept as the last one.
    expect(link.noted, isEmpty);
    // The steps so far, the failed one with its why; nothing more is asked.
    expect(find.textContaining('已有档案，没改'), findsOneWidget);
    expect(find.textContaining('装不上：没有权限'), findsOneWidget);
    expect(find.text('✗'), findsOneWidget);
    expect(find.text('✓'), findsNWidgets(3));
    expect(result.isCompleted, isFalse);
    expect(link.hostSets, isEmpty);
    await tester.tap(find.byKey(const Key('onboard-retry')));
    await tester.pumpAndSettle();
    expect(link.inits, hasLength(2));
    // 15 minutes is what a new Host has already: nothing to set.
    expect(link.hostSets, isEmpty);
    expect(result.isCompleted, isTrue);
    expect(await result.future, isTrue);
    expect(find.byType(Dialog), findsNothing);
    // At work: the call given is the last one, for the next 上岗 on any device.
    expect(link.noted, ['峻哥']);
  });

  testWidgets('phone form on a wide screen: a page, not a dialog', (tester) async {
    await open(tester, OnboardLink()..phone = true, size: const Size(1194, 834));
    expect(find.byType(Dialog), findsNothing);
    expect(find.byType(HostOnboard), findsOneWidget);
  });

  testWidgets('the first version takes a note, empty by default', (tester) async {
    final link = OnboardLink();
    final result = await open(tester, link);
    await next(tester);
    await next(tester);
    expect(fieldText(tester, 'onboard-note'), '');
    await tester.enterText(find.byKey(const Key('onboard-note')), ' 先管巡检 ');
    await tester.pump();
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(link.inits.single['note'], '先管巡检');
    expect(await result.future, isTrue);
  });

  testWidgets('an emptied call is the last one too', (tester) async {
    final link = OnboardLink();
    await open(tester, link);
    await tester.enterText(find.byKey(const Key('onboard-call')), '');
    await tester.pump();
    await next(tester);
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(link.inits.single.containsKey('call'), isFalse);
    expect(link.noted, ['']);
  });

  testWidgets('name-line: a name pasted with a line break in it starts the Host with a space', (tester) async {
    final link = OnboardLink();
    await open(tester, link);
    await tester.enterText(find.byKey(const Key('onboard-name')), '小三\u{2028}xi 小加 ');
    await tester.pump();
    expect(fieldText(tester, 'onboard-name'), '小三 xi 小加 ');
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-tool-codex')));
    await tester.pump();
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(link.inits.single['name'], '小三 xi 小加');
  });

  testWidgets('the chosen frequency goes in after the Host is at work', (tester) async {
    final link = OnboardLink();
    final result = await open(tester, link);
    await tester.enterText(find.byKey(const Key('onboard-name')), '小汇');
    await tester.pump();
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-tool-codex')));
    await tester.pump();
    final track = find.byKey(const Key('step-track'));
    await tester.drag(track, Offset(-tester.getSize(track).width / 4, 0));
    await tester.pumpAndSettle();
    expect(find.text('30 分钟一轮'), findsOneWidget);
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(link.inits.single['harness'], 'codex');
    expect(link.inits.single['name'], '小汇');
    expect(link.hostSets.single, {
      'rev': 'r1',
      'set': {'every_minutes': 30},
    });
    expect(await result.future, isTrue);
  });

  testWidgets('the frequency not written: the Host is at work all the same, the button leaves', (tester) async {
    final link = OnboardLink()..setError = 'timeout';
    final result = await open(tester, link);
    await next(tester);
    final track = find.byKey(const Key('step-track'));
    await tester.drag(track, Offset(-tester.getSize(track).width / 4, 0));
    await tester.pumpAndSettle();
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(find.textContaining('巡检频率没写成'), findsOneWidget);
    expect(find.byKey(const Key('onboard-retry')), findsNothing);
    expect(result.isCompleted, isFalse);
    await tester.tap(find.byKey(const Key('onboard-done')));
    await tester.pumpAndSettle();
    expect(await result.future, isTrue);
  });

  testWidgets('a picked avatar goes with host_init', (tester) async {
    final link = OnboardLink()..picked = Uint8List.fromList([1, 2, 3]);
    await open(tester, link);
    await tester.tap(find.byKey(const Key('onboard-avatar')));
    await tester.pumpAndSettle();
    await next(tester);
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(link.inits.single['avatar'], 'AQID');
  });

  testWidgets('a refusal is shown and can be tried again', (tester) async {
    final link = _Refusing();
    final result = await open(tester, link);
    await next(tester);
    await next(tester);
    await tester.tap(find.byKey(const Key('onboard-go')));
    await tester.pumpAndSettle();
    expect(find.textContaining('目录要写完整的路径'), findsOneWidget);
    expect(find.byKey(const Key('onboard-retry')), findsOneWidget);
    expect(result.isCompleted, isFalse);
  });

  testWidgets('closing gives false', (tester) async {
    final result = await open(tester, OnboardLink());
    await tester.tap(find.byKey(const Key('onboard-close')));
    await tester.pumpAndSettle();
    expect(await result.future, isFalse);
  });

  for (final (name, size, scroll) in [('phone', const Size(390, 844), true), ('ipad', const Size(834, 1194), false)]) {
    testWidgets('fits_phone_and_ipad: $name', (tester) async {
      final link = OnboardLink()
        ..answers = [
          {
            'steps': [
              {'step': 'dir', 'ok': true},
              {'step': 'config', 'ok': true, 'note': '已有档案，没改'},
              {'step': 'docs', 'ok': true},
              {'step': 'skills', 'ok': false, 'why': '装不上：没有权限'},
            ],
          },
        ];
      await open(tester, link, size: size);
      // A whole page, not a dialog.
      expect(find.byType(Dialog), findsNothing);
      expect(find.byType(HostOnboard), findsOneWidget);
      expectFits(tester, 'step 1', scroll: scroll);
      await next(tester);
      expectFits(tester, 'step 2', scroll: scroll);
      await next(tester);
      expectFits(tester, 'step 3', scroll: scroll);
      await tester.tap(find.byKey(const Key('onboard-go')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('onboard-retry')), findsOneWidget);
      expectFits(tester, 'result', scroll: scroll);
    });
  }
}

/// A service that refuses the request before any step.
class _Refusing extends OnboardLink {
  @override
  Future<Map<String, dynamic>> hostInit(String deviceId, Map body) async {
    inits.add(body);
    return {
      'steps': [
        {'step': 'dir', 'ok': false, 'why': '目录要写完整的路径'},
      ],
    };
  }
}
