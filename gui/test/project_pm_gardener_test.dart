// 畅想家 (host roles and maze spec §4): one per key, kept in the center service's `context` document as
// `free.gardener`; set through the same read-change-write as 项目经理, refused as `rapp ctx pm free` refuses.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/project_pm_model.dart';

import 'ui/project_pm_test.dart' show FakeCenter, FakeLogic;

void main() {
  late FakeCenter center;

  ProjectPms pms() => ProjectPms(
    center: () => center,
    whyNot: () => PmBlock.noCenter,
    logic: () => FakeLogic(),
    own: () => '250068177',
  );

  setUp(() => center = FakeCenter());

  test('the gardener is read with the managers', () async {
    center.data = {
      'v': 1,
      'projects': {'p1': {'pm': '250068177'}},
      'free': {'gardener': '537063009'},
    };
    final m = pms();
    await m.refresh();
    expect(m.gardener, '537063009');
    expect(m.pmOf('p1'), '250068177');
  });

  test('gardener set switches and clear removes', () async {
    final m = pms();
    await m.refresh();
    expect(m.gardener, isNull);
    await m.setGardener('537063009');
    expect(m.gardener, '537063009');
    expect((center.data as Map)['free'], {'gardener': '537063009'});
    expect((center.data as Map)['projects'], isNotEmpty, reason: 'the projects stay');
    await m.setGardener('250068177');
    expect(m.gardener, '250068177');
    await m.setGardener(null);
    expect(m.gardener, isNull);
    expect((center.data as Map).containsKey('free'), isFalse);
  });

  test('a device not on the key is refused', () async {
    final m = pms();
    await expectLater(m.setGardener('999999999'), throwsA(isA<PmFailed>().having((e) => e.code, 'code', 'not_same_key')));
    expect(m.gardener, isNull);
  });

  test('the center service down: PmFailed', () async {
    final m = pms();
    center.down = true;
    await expectLater(m.setGardener('537063009'), throwsA(isA<PmFailed>()));
  });

  test('changed meanwhile: made again on the new copy', () async {
    final m = pms();
    await m.refresh();
    center.meanwhile = (9, {
      'v': 1,
      'projects': {'p3': {'pm': '811111111'}},
    });
    await m.setGardener('537063009');
    expect((center.data as Map)['projects'], {'p3': {'pm': '811111111'}});
    expect(m.gardener, '537063009');
  });

  test('projectsOf lists the device\'s projects', () async {
    center.data = {
      'v': 1,
      'projects': {
        'p1': {'pm': '250068177'},
        'p2': {'pm': '537063009'},
        'p3': {'pm': '250068177'},
      },
    };
    final m = pms();
    await m.refresh();
    expect(m.projectsOf('250068177'), {'p1', 'p3'});
    expect(m.projectsOf('811111111'), isEmpty);
  });
}
