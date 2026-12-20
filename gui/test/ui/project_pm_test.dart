// 项目经理 on screen (ctx-project-pm): the line (set, none, offline, no Host, no center service), the picker (pick a
// device, 去掉, a refusal, why it cannot be set), and the read-change-write against a center service that changed
// meanwhile. The center service and the shared code are fakes here; the hub's side has its own tests in Rust.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/project_pm_model.dart';
import 'package:rapp/ui/project_pm.dart';

import 'helpers.dart';

/// A center service in memory: the `context` document and the devices of the key.
class FakeCenter implements PmCenter {
  int at = 5;
  Object? data = {
    'v': 1,
    'projects': {
      'p1': {'repo': 'git@x:rapp', 'pm': '250068177'},
      'p2': {'repo': 'git@x:hemory'},
    },
  };
  Set<String> keyDevices = {'250068177', '537063009', '811111111'};
  bool down = false;

  /// The next write finds this copy there instead (someone else wrote meanwhile).
  (int, Object?)? meanwhile;
  final writes = <(int, int, Object?)>[];

  @override
  Future<(int, Object?)> read() async {
    if (down) throw Exception('down');
    return (at, data);
  }

  @override
  Future<(int, Object?)?> write(int newAt, int base, Object? d) async {
    if (down) throw Exception('down');
    if (meanwhile case final m?) {
      meanwhile = null;
      at = m.$1;
      data = m.$2;
    }
    if (base != at) return (at, data);
    writes.add((newAt, base, d));
    at = newAt;
    data = d;
    return null;
  }

  @override
  Future<Set<String>> devices() async {
    if (down) throw Exception('down');
    return keyDevices;
  }
}

/// What the hub answers, for the test: the field, and the rule of the key.
class FakeLogic implements PmLogic {
  @override
  Future<Map<String, String>> read(Object? data) async {
    final ps = (data as Map?)?['projects'];
    return {
      if (ps is Map)
        for (final e in ps.entries)
          if (e.value is Map && (e.value as Map)['pm'] is String) e.key as String: (e.value as Map)['pm'] as String,
    };
  }

  @override
  Future<({Object? data, String? refused})> change(
    Object? data, {
    required String project,
    required String? device,
    String? own,
    required Iterable<String> known,
  }) async {
    if (device != null && device != own && !known.contains(device)) return (data: null, refused: 'not_same_key');
    final doc = Map<String, Object?>.from(data as Map);
    final ps = Map<String, Object?>.from(doc['projects'] as Map);
    final p = Map<String, Object?>.from((ps[project] as Map?) ?? {});
    if (device == null) {
      p.remove('pm');
    } else {
      p['pm'] = device;
    }
    ps[project] = p;
    doc['projects'] = ps;
    return (data: doc, refused: null);
  }
  @override
  Future<String?> gardener(Object? data) async {
    final f = (data as Map?)?['free'];
    return f is Map && f['gardener'] is String ? f['gardener'] as String : null;
  }

  @override
  Future<({Object? data, String? refused})> changeGardener(
    Object? data, {
    required String? device,
    String? own,
    required Iterable<String> known,
  }) async {
    if (device != null && device != own && !known.contains(device)) return (data: null, refused: 'not_same_key');
    final doc = Map<String, Object?>.from((data as Map?) ?? {'v': 1, 'projects': {}});
    final free = Map<String, Object?>.from((doc['free'] as Map?) ?? {});
    if (device == null) {
      free.remove('gardener');
    } else {
      free['gardener'] = device;
    }
    if (free.isEmpty) {
      doc.remove('free');
    } else {
      doc['free'] = free;
    }
    return (data: doc, refused: null);
  }
}

/// Mac-A runs 森·太一 here, Mac-B (高桥·健二) is offline, the mini has no Host on duty.
PmDevice info(String id) => switch (id) {
  '250068177' => const PmDevice(id: '250068177', name: 'Mac-A', host: '森·太一', online: true, here: true),
  '537063009' => const PmDevice(id: '537063009', name: 'Mac-B', online: false),
  '811111111' => const PmDevice(id: '811111111', name: 'mini', online: true),
  _ => PmDevice(id: id, name: id, online: false),
};

void main() {
  late FakeCenter center;
  late bool useCenter;

  ProjectPms pms({bool hub = true, PmLogic? logic}) => ProjectPms(
    center: () => useCenter ? center : null,
    whyNot: () => PmBlock.noCenter,
    logic: () => hub ? (logic ?? FakeLogic()) : null,
    own: () => '250068177',
  );

  setUp(() {
    center = FakeCenter();
    useCenter = true;
  });

  Future<void> show(WidgetTester tester, ProjectPms m, {String project = 'p1', String name = 'rapp'}) async {
    tester.view.physicalSize = const Size(900, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      wrap(
        SizedBox(
          width: 480,
          child: ProjectPmLine(pms: m, project: project, projectName: name, info: info),
        ),
      ),
    );
    await tester.runAsync(() => m.refresh());
    await tester.pump();
  }

  String plain(InlineSpan s) => switch (s) {
    TextSpan(:final text, :final children) => (text ?? '') + (children ?? const <InlineSpan>[]).map(plain).join(),
    WidgetSpan(:final Text child) => child.data ?? '',
    _ => '',
  };

  String words(WidgetTester tester, String project) =>
      plain(tester.widget<Text>(find.byKey(Key('pm-words-$project'))).textSpan!);

  group('the line', () {
    testWidgets('says who: the Host and the device', (tester) async {
      await show(tester, pms());
      expect(words(tester, 'p1'), '项目经理：森·太一 · Mac-A（本机）');
    });

    testWidgets('says when there is none', (tester) async {
      await show(tester, pms(), project: 'p2', name: 'hemory');
      expect(words(tester, 'p2'), '还没有项目经理');
    });

    testWidgets('marks one that is offline, and one without a Host on duty', (tester) async {
      (center.data as Map)['projects'] = {
        'p1': {'pm': '537063009'},
        'p2': {'pm': '811111111'},
      };
      final m = pms();
      await show(tester, m);
      expect(words(tester, 'p1'), '项目经理：Mac-B · 没有在岗的 Host · 不在线');
      // The marks are whole: 「不在线」 never splits across lines.
      expect(find.descendant(of: find.byKey(const Key('pm-words-p1')), matching: find.text(' · 不在线')), findsOneWidget);
      await tester.pumpWidget(
        wrap(
          SizedBox(
            width: 480,
            child: ProjectPmLine(pms: m, project: 'p2', projectName: 'hemory', info: info),
          ),
        ),
      );
      expect(words(tester, 'p2'), '项目经理：mini · 没有在岗的 Host');
    });

    testWidgets('says there is no center service', (tester) async {
      useCenter = false;
      await show(tester, pms());
      expect(words(tester, 'p1'), '项目经理：没用中心服务');
    });

    testWidgets('says the center service cannot be reached', (tester) async {
      center.down = true;
      await show(tester, pms());
      expect(words(tester, 'p1'), '项目经理：连不上中心服务');
    });
  });

  group('the picker', () {
    Future<void> open(WidgetTester tester) async {
      await tester.tap(find.byKey(const Key('pm-line-p2')));
      await tester.pump();
      await tester.runAsync(() => Future<void>.delayed(Duration.zero));
      await tester.pumpAndSettle();
    }

    testWidgets('lists the devices of the key with their Host and state, and sets one', (tester) async {
      final m = pms();
      await show(tester, m, project: 'p2', name: 'hemory');
      await open(tester);
      expect(find.text('hemory 的项目经理'), findsOneWidget);
      expect(find.text('Mac-A（本机）'), findsOneWidget);
      expect(find.text('森·太一 · 在线', findRichText: true), findsOneWidget);
      expect(find.text('没有在岗的 Host · 不在线', findRichText: true), findsOneWidget);
      expect(find.text('没有在岗的 Host · 在线', findRichText: true), findsOneWidget);
      // Nothing to take away yet.
      expect(find.byKey(const Key('pm-clear')), findsNothing);
      await tester.tap(find.byKey(const Key('pm-option-537063009')));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsNothing);
      expect(((center.data as Map)['projects'] as Map)['p2'], {'repo': 'git@x:hemory', 'pm': '537063009'});
      // The other project stays as it was.
      expect(((center.data as Map)['projects'] as Map)['p1'], {'repo': 'git@x:rapp', 'pm': '250068177'});
      expect(center.writes.single.$2, 5);
      expect(words(tester, 'p2'), '项目经理：Mac-B · 没有在岗的 Host · 不在线');
    });

    testWidgets('去掉 removes it', (tester) async {
      final m = pms();
      await show(tester, m);
      await tester.tap(find.byKey(const Key('pm-line-p1')));
      await tester.pump();
      await tester.runAsync(() => Future<void>.delayed(Duration.zero));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('pm-clear')));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsNothing);
      expect(((center.data as Map)['projects'] as Map)['p1'], {'repo': 'git@x:rapp'});
      expect(words(tester, 'p1'), '还没有项目经理');
    });

    testWidgets('a refusal stays in the picker and nothing is written', (tester) async {
      final m = pms();
      await show(tester, m, project: 'p2', name: 'hemory');
      await open(tester);
      // The key's list changed after the picker listed it: the shared rule says no.
      center.keyDevices = {'537063009'};
      await tester.tap(find.byKey(const Key('pm-option-811111111')));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsOneWidget);
      // It names the device, and the list is asked again: the one refused is gone.
      expect(find.textContaining('mini 不在这把钥匙下，没设。', findRichText: true), findsOneWidget);
      expect(find.byKey(const Key('pm-option-811111111')), findsNothing);
      expect(find.byKey(const Key('pm-option-537063009')), findsOneWidget);
      expect(center.writes, isEmpty);
    });

    testWidgets('without a center service it says why it cannot be set', (tester) async {
      useCenter = false;
      final m = pms();
      await show(tester, m, project: 'p2', name: 'hemory');
      await open(tester);
      expect(find.byKey(const Key('pm-blocked')), findsOneWidget);
      expect(find.textContaining('这台设备没有用中心服务，所以设不了项目经理。'), findsOneWidget);
      expect(find.textContaining('同一把钥匙、用着同一个中心服务的设备才能设'), findsOneWidget);
      expect(find.byKey(const Key('pm-option-250068177')), findsNothing);
      expect(find.byKey(const Key('pm-clear')), findsNothing);
      await tester.tap(find.byKey(const Key('pm-close')));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsNothing);
    });
  });

  group('the chip on 全景', () {
    Future<void> chip(WidgetTester tester, ProjectPms m, String project, String name) async {
      tester.view.physicalSize = const Size(900, 900);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(wrap(ProjectPmChip(pms: m, project: project, projectName: name, info: info)));
      await tester.runAsync(() => m.refresh());
      await tester.pump();
    }

    String label(WidgetTester tester) => tester.widget<Text>(find.byKey(const Key('count-project-pm-label'))).data!;

    testWidgets('with none it offers to set one, and setting it there shows who', (tester) async {
      final m = pms();
      await chip(tester, m, 'p2', 'hemory');
      expect(label(tester), '设项目经理');
      await tester.tap(find.byKey(const Key('count-project-pm')));
      await tester.pump();
      await tester.runAsync(() => Future<void>.delayed(Duration.zero));
      await tester.pumpAndSettle();
      expect(find.text('hemory 的项目经理'), findsOneWidget);
      await tester.tap(find.byKey(const Key('pm-option-250068177')));
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
      await tester.pumpAndSettle();
      expect(find.byType(AlertDialog), findsNothing);
      expect(((center.data as Map)['projects'] as Map)['p2'], {'repo': 'git@x:hemory', 'pm': '250068177'});
      expect(label(tester), '森·太一');
    });

    testWidgets('a device with no Host on duty shows its own name', (tester) async {
      (center.data as Map)['projects'] = {
        'p1': {'pm': '537063009'},
      };
      await chip(tester, pms(), 'p1', 'rapp');
      expect(label(tester), 'Mac-B');
    });

    testWidgets('without a center service it still opens, to say why', (tester) async {
      useCenter = false;
      await chip(tester, pms(), 'p1', 'rapp');
      expect(label(tester), '项目经理');
      await tester.tap(find.byKey(const Key('count-project-pm')));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('pm-blocked')), findsOneWidget);
    });
  });

  group('the model', () {
    test('a document changed meanwhile is changed again on the new copy', () async {
      final m = pms();
      center.meanwhile = (
        9,
        {
          'v': 1,
          'projects': {
            'p1': {'repo': 'git@x:rapp', 'pm': '250068177'},
            'p2': {'repo': 'git@x:hemory'},
            'p3': {'repo': 'new'},
          },
        },
      );
      await m.set('p2', '811111111');
      final ps = (center.data as Map)['projects'] as Map;
      expect(ps['p3'], {'repo': 'new'});
      expect(ps['p2'], {'repo': 'git@x:hemory', 'pm': '811111111'});
      expect(center.writes.single.$2, 9);
      expect(center.writes.single.$1, greaterThan(9));
      expect(m.pmOf('p2'), '811111111');
    });

    test('this computer needs no list of the key', () async {
      center.keyDevices = {};
      final m = pms();
      await m.set('p2', '250068177');
      expect(m.pmOf('p2'), '250068177');
    });

    test('without the hub it cannot read nor set', () async {
      final m = pms(hub: false);
      await m.refresh();
      expect(m.blocked, PmBlock.noHub);
      expect(m.set('p2', null), throwsA(isA<PmFailed>().having((e) => e.words, 'words', contains('rApp 还没准备好'))));
    });

    test('a center service that goes away while writing says so', () async {
      final m = pms();
      center.down = true;
      expect(m.set('p2', '537063009'), throwsA(isA<PmFailed>().having((e) => e.words, 'words', contains('连不上中心服务'))));
    });
  });
}
