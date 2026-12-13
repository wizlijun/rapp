// Screenshots for SF-261213-15 (Paper's keyboard focus, popups with no motion, solid selection; Bull's remaining
// warnings with ⚠ / ✕), for the owner to look at. Not part of the suite:
//   RAPP_POLISH_SHOTS=<dir> flutter test test/ui/theme_polish_shots_test.dart
// writes paper-focus-card.png, paper-dialog.png, paper-selection.png, bull-trust.png, bull-diag.png, bull-diag-log.png
// and bull-host-settings-warn.png there.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/pages/trust_page.dart';
import 'package:rapp/trust_model.dart';
import 'package:rapp/ui/alert_marks.dart' show alertWarnIcon;
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/diag_sheet.dart';
import 'package:rapp/ui/host_act_dialogs.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/paper_focus.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';

import 'host_settings_page_test.dart' show FakeLink, modelsFixture, profile;
import 'paper_screens.dart' show loadShotFonts;

class _Trust implements TrustSource {
  _Trust(this.view);
  final TrustView view;
  @override
  String get deviceName => '工作室 Mac';
  @override
  Future<TrustView> load() async => view;
  @override
  Future<TrustView> set(String kind, {required bool open, String? text}) async => view;
  @override
  Future<TrustView> decline(String kind, {String? text}) async => view;
  @override
  Future<TrustView> regret(AuditLine line) async => view;
}

List<AuditLine> _allowed(String kind, int n, {String? text}) => [
      for (var i = 0; i < n; i++) AuditLine(100 + i, 'send', 'person', 'allowed_once', kinds: [kind], text: text, host: true),
    ];

List<Map<String, dynamic>> _draftRows(ModelTable table) => [
      for (final v in Vendor.values)
        for (final t in Tier.values)
          {'vendor': v.name, 'model': table.tiers[v]![t]!.model, 'effort': table.tiers[v]![t]!.effort.abbr, 'tier': t.name},
    ];

void main() {
  final dir = Platform.environment['RAPP_POLISH_SHOTS'];
  final shot = GlobalKey(debugLabel: 'polish-shot');

  setUpAll(() async {
    if (dir == null) return;
    Directory(dir).createSync(recursive: true);
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    await loadShotFonts();
  });

  Future<void> size(WidgetTester tester, Size s) async {
    tester.view.physicalSize = s;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.binding.setSurfaceSize(s);
    addTearDown(() => tester.binding.setSurfaceSize(null));
  }

  Future<void> save(WidgetTester tester, String name, {double ratio = 1}) async {
    expect(tester.takeException(), isNull, reason: name);
    final boundary = shot.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await boundary.toImage(pixelRatio: ratio);
      final bytes = await image.toByteData(format: ui.ImageByteFormat.png);
      File('$dir/$name').writeAsBytesSync(bytes!.buffer.asUint8List());
    });
  }

  /// The app's MaterialApp with the real paperScope (PaperFocusRing in it), inside the shot's boundary.
  Widget app(RappTheme theme, Widget home, {Widget Function(Widget child)? around}) => RepaintBoundary(
        key: shot,
        child: MaterialApp(
          key: UniqueKey(),
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(theme, textSize: 13, platform: TargetPlatform.macOS),
          builder: (context, child) => paperScope(context, theme, around == null ? child! : around(child!)),
          home: home,
        ),
      );

  // ---- a. Paper: the keyboard focus on a card ----
  testWidgets('a paper focus on a card', skip: dir == null, (tester) async {
    await size(tester, const Size(720, 520));
    Widget card(String title, String prog, String status, Lamp lamp, AiRun ai, RappTokens t, TextStyle? small) {
      final lines = cardLines(
        title: title,
        kind: CardKind.cli,
        program: prog,
        status: CardPart(status, lamp == Lamp.waiting ? CardTone.attention : CardTone.plain),
        where: 'Ghostty',
      );
      return SessionCard(
        key: Key('card-$title'),
        frameKey: Key('card-frame-$title'),
        lamp: lamp,
        title: title,
        second: CardSecondLine(lines, style: small),
        spoken: lines.spoken,
        menu: CardMenu(detail: CardDetail(lines: lines)),
        model: modelMarkOf(ai),
        border: rowBorder(lamp, t),
        backdrop: rowBackdrop(lamp, t),
        onTap: () {},
      );
    }

    await tester.pumpWidget(app(
      RappTheme.paper,
      Scaffold(body: Builder(builder: (context) {
        final t = RappTokens.of(context);
        final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
        return Container(
          color: t.bg,
          padding: const EdgeInsets.all(32),
          child: SizedBox(
            width: 380,
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Align(alignment: Alignment.centerLeft, child: RappButton.primary(key: const Key('btn'), label: '新建终端', onPressed: () {})),
              const SizedBox(height: 20),
              card('审查登录改动', 'claude', '在干活', Lamp.active, const AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high'), t, small),
              const SizedBox(height: 12),
              card('官网文案', 'agy', '等确认', Lamp.waiting, const AiRun(prog: 'agy', model: 'gemini-4-neon-high'), t, small),
              const SizedBox(height: 12),
              card('查 API 文档', 'codex', '空闲', Lamp.idle, const AiRun(prog: 'codex', model: 'gpt-6.2-sol', effort: 'medium'), t, small),
            ]),
          ),
        );
      })),
    ));
    await tester.pump();
    bool onCard() {
      var found = false;
      FocusManager.instance.primaryFocus?.context?.visitAncestorElements((e) {
        final k = e.widget.key;
        if (k is ValueKey<String> && k.value == 'card-官网文案') found = true;
        return !found;
      });
      return found;
    }

    for (var i = 0; i < 12 && !onCard(); i++) {
      await tester.sendKeyEvent(LogicalKeyboardKey.tab);
      await tester.pump();
      await tester.pump();
    }
    expect(onCard(), isTrue, reason: 'Tab got to the card');
    expect(find.byKey(PaperFocusRing.ringKey), findsOneWidget);
    await save(tester, 'paper-focus-card.png', ratio: 2);
    await tester.pumpWidget(const SizedBox());
  });

  // ---- b. Paper: a dialog in its first frame ----
  testWidgets('b paper dialog first frame', skip: dir == null, (tester) async {
    await size(tester, const Size(900, 560));
    await tester.pumpWidget(app(
      RappTheme.paper,
      Scaffold(body: Builder(builder: (context) {
        final t = RappTokens.of(context);
        return Container(
          color: t.bg,
          alignment: Alignment.center,
          child: RappButton.primary(
            key: const Key('open'),
            label: '重新上岗',
            onPressed: () => confirmHostRestart(context, '小明', '改登录页'),
          ),
        );
      })),
    ));
    await tester.pump();
    await tester.tap(find.byKey(const Key('open')));
    await tester.pump();
    await save(tester, 'paper-dialog.png');
    await tester.pumpWidget(const SizedBox());
  });

  // ---- c. Paper: selected words in an input ----
  testWidgets('c paper selection', skip: dir == null, (tester) async {
    await size(tester, const Size(560, 220));
    const words = '审查登录改动 review the login change 再发版';
    final c = TextEditingController(text: words);
    addTearDown(c.dispose);
    await tester.pumpWidget(app(
      RappTheme.paper,
      Scaffold(body: Builder(builder: (context) {
        final t = RappTokens.of(context);
        return Container(
          color: t.bg,
          padding: const EdgeInsets.all(32),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            TextField(key: const Key('field'), controller: c, decoration: const InputDecoration(labelText: '标注')),
          ]),
        );
      })),
    ));
    await tester.pump();
    await tester.showKeyboard(find.byKey(const Key('field')));
    await tester.pump();
    // 「登录改动 review the」 selected.
    c.selection = TextSelection(baseOffset: 2, extentOffset: words.indexOf(' login'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    await save(tester, 'paper-selection.png', ratio: 2);
    await tester.pumpWidget(const SizedBox());
  });

  // ---- d. Bull: the 放行 page with its warning ----
  testWidgets('d bull trust page', skip: dir == null, (tester) async {
    await size(tester, const Size(720, 900));
    final view = TrustView(
      why: '放行记录读不了，当作什么都没放开',
      seen: [..._allowed('touch', 5), ..._allowed('lit:0123456789abcdef', 5, text: 'make test')],
      open: const [TrustOpen('read-only')],
      recent: const [
        AuditLine(5, 'send', 'term', 'denied', kinds: ['touch']),
        AuditLine(4, 'send', 'person', 'allowed_once', kinds: ['touch'], host: true),
        AuditLine(3, 'send', 'term', 'open', kinds: ['read-only'], by: ['read-only']),
      ],
    );
    await tester.pumpWidget(app(RappTheme.bull, TrustPage(source: _Trust(view))));
    for (var i = 0; i < 5; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
    // ignore: avoid_print
    print('bull-trust: ⚠ icon size ${tester.getSize(find.byIcon(alertWarnIcon).first)}, '
        'DefaultTextStyle font size where TrustPage builds it ${DefaultTextStyle.of(tester.element(find.byType(TrustPage))).style.fontSize}, '
        'inside its ListView ${DefaultTextStyle.of(tester.element(find.text(trustNote))).style.fontSize}');
    await save(tester, 'bull-trust.png');
    await tester.pumpWidget(const SizedBox());
  });

  // ---- e. Bull: the diag sheet with a paused plan's note, and 执行记录 with 没成 ----
  testWidgets('e bull diag sheet', skip: dir == null, (tester) async {
    await size(tester, const Size(1000, 900));
    const run = '20261213-150000';
    Map<String, dynamic> answer(Map<String, dynamic> b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'claude'},
          'log' => {
              'ok': true,
              'records': [
                {
                  'ts': DateTime(2026, 12, 13, 15, 9).millisecondsSinceEpoch ~/ 1000, 'run': run, 'plan': 1,
                  'title': '暂停 Host 的每小时备份', 'ok': false, 'error': '方案刚改过，再看一眼', 'by': {'via': 'app'},
                },
                {
                  'ts': DateTime(2026, 12, 13, 15, 2).millisecondsSinceEpoch ~/ 1000, 'run': run, 'plan': 2,
                  'title': '关掉没人看的终端', 'ok': true, 'by': {'via': 'app'},
                },
              ],
            },
          _ => b['run'] == null
              ? {'ok': true, 'state': 'none'}
              : {
                  'ok': true,
                  'run': run,
                  'tool': 'claude',
                  'term': 't9',
                  'state': 'ready',
                  'summary': 'Host 的周报很慢',
                  'plans': [
                    {
                      'n': 3, 'title': '暂停 Host 的周报', 'why': '周报很慢', 'effect': '周报停掉', 'kind': 'pause_host_cron',
                      'jobs': ['weekly'], 'runnable': false, 'note': '定时任务里没有 weekly',
                    },
                  ],
                },
        };
    await tester.pumpWidget(app(
      RappTheme.bull,
      Scaffold(
        body: Builder(
          builder: (c) => Center(
            child: TextButton(
              key: const Key('opener'),
              onPressed: () => showDialog<void>(
                context: c,
                builder: (_) => DiagSheet(name: 'mini', ask: (b) async => answer(b), now: () => DateTime(2026, 12, 13, 15, 5)),
              ),
              child: const Text('open'),
            ),
          ),
        ),
      ),
    ));
    Future<void> settle() async {
      for (var i = 0; i < 5; i++) {
        await tester.pump();
      }
      await tester.pump(const Duration(milliseconds: 400));
    }

    await tester.tap(find.byKey(const Key('opener')));
    await settle();
    expect(find.byKey(const Key('diag-note-3')), findsOneWidget);
    await save(tester, 'bull-diag.png');
    await tester.tap(find.byKey(const Key('diag-log')));
    await settle();
    expect(find.byKey(const Key('diag-log-failed')), findsOneWidget);
    await save(tester, 'bull-diag-log.png');
    await tester.tap(find.byKey(const Key('diag-log-close')));
    await settle();
    await tester.tap(find.byKey(const Key('diag-close')));
    await settle();
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 1));
  });

  // ---- f. Bull: Host settings, 模型 with a line it could not read ----
  testWidgets('f bull Host settings with a warning', skip: dir == null, (tester) async {
    await size(tester, const Size(1440, 900));
    final bad = modelsFixture(rows: _draftRows(ModelTable.current!).take(12).toList(), errors: [
      {'line': 9, 'text': '| Anthropic | opus | H |', 'why': '要有 4 格：厂家、型号、深度、档'},
    ]);
    await tester.pumpWidget(RepaintBoundary(
      key: shot,
      child: MaterialApp(
        key: UniqueKey(),
        debugShowCheckedModeBanner: false,
        theme: themeDataFor(RappTheme.bull, textSize: 15, platform: TargetPlatform.macOS),
        builder: (_, c) => HostProfilesScope(
          profiles: HostProfiles((id, tag) async => profile()),
          child: HostSettingsScope(link: FakeLink()..models = bad, child: c!),
        ),
        home: const HostSettingsPage('dev1'),
      ),
    ));
    await tester.pump();
    await tester.pump();
    await tester.pump();
    await tester.tap(find.byKey(const Key('host-tab-模型')));
    await tester.pump(const Duration(milliseconds: 400));
    await save(tester, 'bull-host-settings-warn.png');
    await tester.pumpWidget(const SizedBox());
  });
}
