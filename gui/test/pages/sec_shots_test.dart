// Pictures of 安全巡检 for a person to look at (security patrol spec §5.3, §6.3–§6.4): not a check, skipped unless asked for with
//   flutter test test/pages/sec_shots_test.dart --dart-define=RAPP_SHOTS_DIR=<an existing directory>
// Dark (matrix) and light (paper): the page's list, the 中 finding's detail (sketch 1), and the daily line as the phone's
// home message card. Third round: 交给 Host (dark and light), the crew on duty, and Android's lock-screen notification of
// the 高 count (a likeness drawn here, dark in Chinese and light in English). Fourth round: 吊销这台 asked on a computer,
// and explained on a phone (dark and light). The IPs are documentation ones (203.0.113.x,
// 198.51.100.x, 192.0.2.x), not real homes.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/pages/pages_l10n.dart';
import 'package:rapp/pages/sec_model.dart';
import 'package:rapp/pages/sec_page.dart';
import 'package:rapp/pages/sec_source.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/tokens.dart';

import 'sec_fixture.dart';

const _dir = String.fromEnvironment('RAPP_SHOTS_DIR');

Future<void> _font(String family, List<String> paths) async {
  final l = FontLoader(family);
  var any = false;
  for (final p in paths) {
    final f = File(p);
    if (!f.existsSync()) continue;
    final bytes = f.readAsBytesSync();
    l.addFont(Future.value(ByteData.view(bytes.buffer)));
    any = true;
  }
  if (any) await l.load();
}

/// A few 低: one per rule that only says 低, and one already dealt with.
List<Map<String, dynamic>> _lows() => [
      {
        'id': '1c1c1c1c1c1c',
        'rule': ['L6'],
        'level': '低',
        'title': '一台没见过的设备连 Brece M4，被拒了 3 次',
        'subject': {'fp8': '7e7e7e7e', 'mine': false},
        'from': {'ip': '198.51.100.77', 'ip2': '198.51.x.x', 'seen': false},
        'count': 3,
        'first': '2026-12-29T13:20:00Z',
        'last': '2026-12-29T13:31:00Z',
        'evidence': [
          {'source': '111111111', 'date': '2026-12-29', 'n': 3},
        ],
        'actions': ['正常', '30 天别报'],
        'state': '新',
      },
      {
        'id': '2d2d2d2d2d2d',
        'rule': ['L8'],
        'level': '低',
        'title': 'iPhoneDuo 从一个没见过的地方连进来',
        'subject': {'id': '938893344', 'name': 'iPhoneDuo', 'fp8': '93889334', 'mine': true},
        'from': {'ip': '192.0.2.45', 'ip2': '192.0.x.x', 'seen': false},
        'count': 6,
        'first': '2026-12-29T09:40:00Z',
        'last': '2026-12-29T10:15:00Z',
        'actions': ['正常', '30 天别报'],
        'state': '新',
        'scope': '192.0.x.x',
      },
      {
        'id': '3e3e3e3e3e3e',
        'rule': ['L7'],
        'level': '低',
        'title': 'PodcastMan 上输错了 3 次密码，随后登录成功',
        'subject': {'id': '222222222', 'name': 'PodcastMan', 'fp8': '22222222', 'mine': true},
        'count': 3,
        'first': '2026-12-29T01:05:00Z',
        'last': '2026-12-29T01:07:00Z',
        'actions': ['正常', '30 天别报'],
        'state': '已看',
      },
      {
        'id': '0a0b0c0d0e0f',
        'rule': ['A1'],
        'level': '低',
        'title': 'iPadmini 半夜开了 Brece M4 的终端',
        'subject': {'id': '333333333', 'name': 'iPadmini', 'fp8': '33333333', 'mine': true},
        'count': 1,
        'first': '2026-12-28T18:10:00Z',
        'last': '2026-12-28T18:10:00Z',
        'actions': ['正常', '30 天别报'],
        'state': '正常',
        'quiet_until': '2027-01-27T00:00:00Z',
      },
    ];

/// The fixture's 12-28 case and new device, with documentation IPs, and the 低 above; learnt, so the daily line is
/// only the numbers.
Map<String, dynamic> _reply({bool? host, Map<String, dynamic>? crew}) {
  final r = secLsFixture(learning: false, host: host, crew: crew);
  final f = (r['findings'] as List).cast<Map<String, dynamic>>();
  final medium = f.firstWhere((x) => x['id'] == '6f04830ce915');
  medium['from'] = {'ip': '203.0.113.20', 'ip2': '203.0.x.x', 'seen': true};
  medium['scope'] = '203.0.x.x';
  final high = f.firstWhere((x) => x['id'] == 'a1b2c3d4e5f6');
  high['from'] = {'ip': '198.51.100.4', 'ip2': '198.51.x.x', 'seen': false};
  r['findings'] = [medium, high, ..._lows()];
  r['allow'] = [
    {'rule': 'L8', 'fp8': '90b4b70c', 'scope': '203.0.x.x', 'why': 'ok', 'at': 1798000000, 'until': 1805776000},
    {'rule': '*', 'fp8': 'deadbeef', 'why': 'mine', 'at': 1798000000},
  ];
  return r;
}

/// Answers the page from [_reply]; a button only changes the state, as the service would.
class _Sec implements SecSource {
  _Sec({bool? host, Map<String, dynamic>? crew, this.canSwitch = true}) : reply = _reply(host: host, crew: crew);
  final Map<String, dynamic> reply;

  @override
  final bool canSwitch;

  @override
  Future<SecList> list({int days = 7}) async => SecList.fromJson(reply);

  @override
  Future<SecScan> scan() async => const SecScan();

  @override
  Future<SecSwitch> setOn(bool on, {bool take = false}) async => SecSwitch(status: SecStatus(on: on, me: on));

  @override
  Future<void> handToHost(String text) async {}

  @override
  Future<SecRevoke> revoke(String target) async => const SecRevoke(ok: true, changed: true);

  @override
  Future<SecFinding?> act(String id, String act, {int? days}) async {
    final f = (reply['findings'] as List).cast<Map<String, dynamic>>().firstWhere((f) => f['id'] == id);
    return SecFinding.fromJson({...f, 'state': act == 'seen' ? '已看' : '正常'});
  }
}

void main() {
  final skip = _dir.isEmpty ? 'pictures only on request (RAPP_SHOTS_DIR)' : null;

  setUpAll(() async {
    if (_dir.isEmpty) return;
    final home = Platform.environment['HOME'] ?? '';
    const cjk = ['/System/Library/Fonts/Supplemental/Arial Unicode.ttf', '/Library/Fonts/Arial Unicode.ttf'];
    await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
    // The theme's text is JetBrains Mono; Chinese comes from the first fallback that has it (on a Mac the system
    // finds one; here there is none, so one is loaded under a fallback's name).
    await _font('SF Mono', cjk);
    await _font('PingFang SC', cjk);
    await _font('Inter', cjk);
    await _font('Roboto', cjk);
    await _font('MaterialIcons', ['$home/development/flutter/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf']);
  });

  Future<void> shot(WidgetTester tester, String name) async {
    await tester.runAsync(() async {
      final b = tester.renderObject<RenderRepaintBoundary>(find.byKey(const Key('shot')));
      // Logical sizes below stay under 800, so a picture's long side stays under 1600; the phone's 390×844 does not
      // (1688): shrink it before looking.
      final img = await b.toImage(pixelRatio: 2);
      final data = await img.toByteData(format: ui.ImageByteFormat.png);
      File('$_dir/$name.png').writeAsBytesSync(data!.buffer.asUint8List());
    });
  }

  Future<void> size(WidgetTester tester, Size s) async {
    tester.view.physicalSize = s;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
  }

  Widget app(RappTheme theme, Widget home) => RepaintBoundary(
        key: const Key('shot'),
        child: MaterialApp(debugShowCheckedModeBanner: false, theme: themeDataFor(theme), home: home),
      );

  for (final (theme, look) in [(RappTheme.matrix, 'dark'), (RappTheme.paper, 'light')]) {
    testWidgets('page and detail ($look)', skip: skip != null, (tester) async {
      await size(tester, const Size(560, 780));
      await tester.pumpWidget(app(theme, SecPage(source: _Sec())));
      await tester.pumpAndSettle();
      expect(find.text('安全巡检：昨天 0 件高、2 件中、5 件低'), findsOneWidget);
      await shot(tester, 'sec-page-$look');
      await tester.tap(find.byKey(const Key('sec-finding-6f04830ce915')));
      await tester.pumpAndSettle();
      expect(find.textContaining('203.0.113.20'), findsOneWidget);
      await shot(tester, 'sec-detail-$look');
    });

    testWidgets('daily line on the phone ($look)', skip: skip != null, (tester) async {
      await size(tester, const Size(390, 196));
      final at = DateTime.now();
      final item = HomeItem(
        kind: HomeKind.message,
        id: 'msg\nsec-daily',
        lamp: Lamp.idle,
        what: '消息',
        program: '',
        device: 'Brece M4',
        line: '安全巡检：昨天 0 件高、2 件中、5 件低',
        since: DateTime(at.year, at.month, at.day, 9).millisecondsSinceEpoch ~/ 1000,
        button: HomeButton.gotIt,
        eid: 'sec-daily',
      );
      await tester.pumpWidget(app(
        theme,
        Builder(
          builder: (c) => Scaffold(
            backgroundColor: RappTokens.of(c).bg,
            body: Align(
              alignment: Alignment.topCenter,
              child: Padding(
                padding: const EdgeInsets.all(16),
                child: PhoneCard(item: item, onOpen: null, onButton: () {}),
              ),
            ),
          ),
        ),
      ));
      await tester.pumpAndSettle();
      expect(find.text('安全巡检：昨天 0 件高、2 件中、5 件低'), findsOneWidget);
      await shot(tester, 'sec-daily-$look');
    });

    testWidgets('交给 Host ($look)', skip: skip != null, (tester) async {
      await size(tester, const Size(560, 520));
      await tester.pumpWidget(app(theme, SecPage(source: _Sec(host: true))));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('sec-hand')));
      await tester.pumpAndSettle();
      expect(find.text('已经交给 Host'), findsOneWidget);
      await shot(tester, 'sec-hand-$look');
    });

    testWidgets('吊销这台 on a computer: asked first ($look)', skip: skip != null, (tester) async {
      await size(tester, const Size(560, 520));
      await tester.pumpWidget(app(theme, SecPage(source: _Sec())));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('sec-finding-a1b2c3d4e5f6')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('sec-act-revoke')));
      await tester.pumpAndSettle();
      expect(find.text('吊销 MacBook-Air？'), findsOneWidget);
      await shot(tester, 'sec-revoke-confirm-$look');
    });

    testWidgets('吊销这台 on a phone: how, and where to do it ($look)', skip: skip != null, (tester) async {
      await size(tester, const Size(390, 844));
      await tester.pumpWidget(app(theme, SecPage(source: _Sec(canSwitch: false))));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('sec-finding-a1b2c3d4e5f6')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('sec-act-revoke')));
      await tester.pumpAndSettle();
      expect(find.textContaining('到电脑上的 rApp 里吊销'), findsOneWidget);
      await shot(tester, 'sec-revoke-phone-$look');
    });
  }

  testWidgets('the crew on duty (dark)', skip: skip != null, (tester) async {
    await size(tester, const Size(560, 520));
    const crew = {'term': 'term:pty:00000000000000aa', 'name': '小安', 'used': 2, 'max': 6, 'missed': 0, 'waiting': false};
    await tester.pumpWidget(app(RappTheme.matrix, SecPage(source: _Sec(host: true, crew: crew))));
    await tester.pumpAndSettle();
    expect(find.text('安全巡检小弟：小安 在当班'), findsOneWidget);
    await shot(tester, 'sec-crew-dark');
  });

  for (final (dark, lang) in [(true, 'zh'), (false, 'en')]) {
    testWidgets('Android lock screen: the 高 count (${dark ? 'dark' : 'light'}, $lang)', skip: skip != null, (tester) async {
      await size(tester, const Size(390, 300));
      final w = lookupPagesL10n(Locale(lang));
      await tester.pumpWidget(RepaintBoundary(
        key: const Key('shot'),
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          home: _LockScreen(
              dark: dark,
              title: w.pushTitle,
              text: w.pushSec(2),
              when: lang == 'zh' ? '现在' : 'now',
              date: lang == 'zh' ? '12月30日 星期三' : 'Wed, Dec 30'),
        ),
      ));
      await tester.pumpAndSettle();
      expect(find.text(lang == 'zh' ? '安全巡检：有 2 件要你看' : 'Security check: 2 things need you'), findsOneWidget);
      await shot(tester, 'sec-android-lock-${dark ? 'dark' : 'light'}');
    });
  }
}

/// A likeness of Android's lock screen with rApp's notification on it (Alerts.kt: the small icon, the title, the text; the
/// channel of needs): the clock and one card, as the system draws them in dark or light.
class _LockScreen extends StatelessWidget {
  const _LockScreen({required this.dark, required this.title, required this.text, required this.when, required this.date});
  final bool dark;
  final String title, text, when, date;

  @override
  Widget build(BuildContext context) {
    final fg = dark ? const Color(0xFFE6E1E5) : const Color(0xFF1C1B1F);
    final sub = dark ? const Color(0xFFCAC4D0) : const Color(0xFF49454F);
    final card = dark ? const Color(0xFF2B2930) : const Color(0xFFF3EDF7);
    return Scaffold(
      backgroundColor: dark ? const Color(0xFF0F1115) : const Color(0xFFDCE3EA),
      body: Padding(
        padding: const EdgeInsets.fromLTRB(16, 28, 16, 16),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text('09:41', textAlign: TextAlign.center, style: TextStyle(fontFamily: 'Roboto', fontSize: 64, fontWeight: FontWeight.w300, color: fg)),
          Text(date, textAlign: TextAlign.center, style: TextStyle(fontFamily: 'Roboto', fontSize: 15, color: sub)),
          const SizedBox(height: 28),
          Container(
            padding: const EdgeInsets.fromLTRB(14, 12, 14, 14),
            decoration: BoxDecoration(color: card, borderRadius: BorderRadius.circular(22)),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Container(
                width: 34,
                height: 34,
                alignment: Alignment.center,
                decoration: const BoxDecoration(color: Color(0xFF2E7D32), shape: BoxShape.circle),
                child: const Text('r', style: TextStyle(fontFamily: 'Roboto', fontSize: 18, fontWeight: FontWeight.w700, color: Colors.white)),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Text('rApp · $when', style: TextStyle(fontFamily: 'Roboto', fontSize: 12, color: sub)),
                  const SizedBox(height: 2),
                  Text(title, style: TextStyle(fontFamily: 'Roboto', fontSize: 15, fontWeight: FontWeight.w600, color: fg)),
                  Text(text, style: TextStyle(fontFamily: 'Roboto', fontSize: 14, color: fg)),
                ]),
              ),
            ]),
          ),
        ]),
      ),
    );
  }
}
