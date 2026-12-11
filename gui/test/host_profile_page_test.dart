import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/host_profile_page.dart';
import 'package:rapp/ui/tokens.dart';

/// The numbers of the spec's §4.6 example.
Map<String, dynamic> spec({bool total = true}) => {
      'name': 'Taichi Mori',
      'named': true,
      'since': '2026-12-04',
      'day': 7,
      'version': {'n': 2, 'since': '2026-12-07', 'note': '换成 Fable 5.2'},
      'avatar': null,
      'avatar_problem': null,
      'ledger': true,
      'at': DateTime(2026, 12, 10, 10, 15).millisecondsSinceEpoch ~/ 1000,
      'today': {
        'days': 1, 'up_pct': 98, 'drops': 0, 'drops_back': 0, 'work_min': 414, 'busy_min': 228, 'sent_pct': 77,
        'usd': null, 'partial': false, 'fee_usd': 6.5, 'fill': 6.4, 'device_fill': 9.0, //
      },
      'period': {
        'days': 4, 'up_pct': 91, 'drops': 1, 'drops_back': 1, 'work_min': 1890, 'busy_min': 1092, 'sent_pct': 64,
        'usd': 182.0, 'partial': false, 'fee_usd': 25.8, 'fill': 7.1, 'device_fill': 9.8, //
      },
      'total': total
          ? {
              'days': 6, 'up_pct': 78, 'drops': 3, 'drops_back': 1, 'work_min': 2640, 'busy_min': 1656, 'sent_pct': 58,
              'usd': 240.0, 'partial': false, 'fee_usd': 45.2, 'fill': 5.3, 'device_fill': 8.1, //
            }
          : null,
      'recent': [
        for (var d = 10; d >= 4; d--) {'date': '2026-12-${d.toString().padLeft(2, '0')}', 'up_pct': 90, 'work_min': 60, 'usd': 10.0},
      ],
    };

/// A profile with a soul change on 12-06 (as `rapp host profile --json` has it).
Map<String, dynamic> withSoul() => {
      ...spec(),
      'recent': [
        for (var d = 10; d >= 4; d--)
          {'date': '2026-12-${d.toString().padLeft(2, '0')}', 'up_pct': 90, 'work_min': 60, 'usd': 10.0, if (d == 6) 'soul': '话少 2→4'},
      ],
      'soul_last': {'date': '2026-12-06', 'words': '话少 3→4'},
      'soul_compare': {
        'date': '2026-12-06',
        'missing': 4,
        'before': {'days': 5, 'work_h': 1.0, 'fill': 5.0, 'asks': 2},
        'after': {'days': 3, 'work_h': 1.3, 'fill': null, 'asks': 1},
      },
    };

Future<void> show(WidgetTester tester, HostProfiles profiles) async {
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(RappTheme.matrix),
    builder: (_, child) => HostProfilesScope(profiles: profiles, child: child!),
    home: const HostProfilePage('dev1'),
  ));
  await tester.pump();
  await tester.pump();
}

void main() {
  testWidgets('the spec numbers, right-aligned, — apart from 0', (tester) async {
    await show(tester, HostProfiles((id, tag) async => spec()));
    expect(find.text('Taichi Mori'), findsOneWidget);
    expect(find.textContaining('第 7 天'), findsOneWidget);
    expect(find.text('入职 2026-12-04 · 第 7 天'), findsOneWidget);
    expect(find.text('第 2 版 · 2026-12-07 起：换成 Fable 5.2'), findsOneWidget);
    expect(find.text('6.4 倍'), findsOneWidget);
    expect(find.text('累计'), findsOneWidget);
    expect(find.text('数算到 10:15。工资是这台设备订阅的全部月费，没有按 Host 和你拆。'), findsOneWidget);
    expect(find.text('最近 14 天'), findsOneWidget);
    // Today has no work amount: —; no drops: 0.
    expect(find.text('—'), findsOneWidget);
    expect(find.text('0'), findsOneWidget);
    expect(find.text('3（自己回来 1）'), findsOneWidget);
    expect(tester.widget<Text>(find.text('6.4 倍')).textAlign, TextAlign.right);
    expect(tester.widget<Text>(find.text('0')).textAlign, TextAlign.right);
    // Tabular figures; 「—」 in the secondary colour, 0 in the normal one.
    for (final s in ['6.4 倍', '0', '—']) {
      expect(tester.widget<Text>(find.text(s)).style?.fontFeatures, contains(const FontFeature.tabularFigures()), reason: s);
    }
    final muted = RappTokens.of(tester.element(find.text('0'))).muted;
    expect(tester.widget<Text>(find.text('—')).style?.color, muted);
    expect(tester.widget<Text>(find.text('0')).style?.color, isNot(muted));
  });

  testWidgets('no total, no 累计 column', (tester) async {
    await show(tester, HostProfiles((id, tag) async => spec(total: false)));
    expect(find.text('累计'), findsNothing);
    expect(find.text('这一期'), findsOneWidget);
    expect(find.text('3（自己回来 1）'), findsNothing);
  });

  testWidgets('the table fits a 375×667 screen', (tester) async {
    tester.view.physicalSize = const Size(375, 667);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await show(tester, HostProfiles((id, tag) async => spec()));
    expect(tester.getBottomLeft(find.text('整台设备')).dy, lessThanOrEqualTo(667));
  });

  testWidgets('a soul change: its day says so, and the weeks before and after', (tester) async {
    tester.view.physicalSize = const Size(800, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await show(tester, HostProfiles((id, tag) async => withSoul()));
    expect(find.text('上次改灵魂前后'), findsOneWidget);
    expect(find.text('灵魂改了：话少 2→4'), findsOneWidget);
    expect(find.text('12-06 改的：话少 3→4'), findsOneWidget);
    expect(find.text('前 7 天'), findsOneWidget);
    expect(find.text('后 7 天还差 4 天'), findsOneWidget);
    expect(find.text('1.3h'), findsOneWidget);
    expect(find.text('2 件'), findsOneWidget);
    expect(find.text('5.0 倍'), findsOneWidget);
  });

  testWidgets('no soul change, no such lines', (tester) async {
    await show(tester, HostProfiles((id, tag) async => spec()));
    expect(find.textContaining('灵魂'), findsNothing);
  });

  testWidgets('a Host switched off says so', (tester) async {
    await show(tester, HostProfiles((id, tag) async => throw ServiceException('component_off')));
    expect(find.text('这台设备的 Host 没打开'), findsOneWidget);
  });
}
