// The screens Paper is looked at on (SF-261213-10): seven real screens, each built the way the app builds it, for the
// before/after shots (paper_shots_test.dart) and for the check that walks Paper's widget tree. Not a test.
// Written so it compiles on the code from before Paper too: no new names (RappTheme.paper, paperScope, paperMedia);
// a theme named 'paper' gets the app's Paper media (no motion, bold text) from [_scope] below.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_stage.dart';
import 'package:rapp/term/term_wire.dart';
import 'package:rapp/ui/card_detail.dart';
import 'package:rapp/ui/card_lines.dart';
import 'package:rapp/ui/card_menu.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/host_act_dialogs.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/model_mark.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/side_panel.dart';
import 'package:rapp/ui/term_tree.dart' show termIndent;
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/working_line.dart';

import '../fakes.dart';
import 'host_settings_page_test.dart' show FakeLink, modelsFixture, profile;

typedef PaperScreen = ({
  String name,
  Size size,
  TargetPlatform platform,
  Future<void> Function(WidgetTester tester, RappTheme theme) pump,
});

/// Around each screen (outside the MaterialApp, so dialogs and menus are in the picture too).
final paperShotKey = GlobalKey(debugLabel: 'paper-shot');

const _mac = Size(1280, 820);
const _phone = Size(390, 844);

List<PaperScreen> paperScreens() => [
      (name: 'overview', size: const Size(1700, 1000), platform: TargetPlatform.macOS, pump: _overview),
      (name: 'cards', size: _mac, platform: TargetPlatform.macOS, pump: _cards),
      (name: 'terminal', size: _mac, platform: TargetPlatform.macOS, pump: _terminal),
      (name: 'host-settings', size: _mac, platform: TargetPlatform.macOS, pump: _hostSettings),
      (name: 'side-panel', size: _mac, platform: TargetPlatform.macOS, pump: _sidePanel),
      (name: 'phone-home', size: _phone, platform: TargetPlatform.iOS, pump: _phoneHome),
      (name: 'dialog', size: _mac, platform: TargetPlatform.macOS, pump: _dialog),
    ];

Future<void> _font(String family, List<String> paths) async {
  final have = [for (final p in paths) if (File(p).existsSync()) p];
  if (have.isEmpty) return;
  final l = FontLoader(family);
  for (final p in have) {
    l.addFont(File(p).readAsBytes().then(ByteData.sublistView));
  }
  await l.load();
}

/// Real fonts where the machine has them (as overview_bottom_shots_test.dart), so the shots read as in the app; the
/// test font draws every glyph a square. For setUpAll.
Future<void> loadShotFonts() async {
  final flutterRoot = Platform.environment['FLUTTER_ROOT'] ?? '';
  await _font('JetBrains Mono', ['assets/fonts/JetBrainsMonoNL-Regular.ttf', 'assets/fonts/JetBrainsMonoNL-Bold.ttf']);
  await _font('Inter', ['/System/Library/Fonts/SFNS.ttf']);
  for (final (f, p) in [
    ('PingFang SC', '/System/Library/Fonts/STHeiti Medium.ttc'),
    ('Hiragino Sans GB', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
    ('SF Mono', '/System/Library/Fonts/STHeiti Medium.ttc'),
    ('Menlo', '/System/Library/Fonts/STHeiti Medium.ttc'),
    ('monospace', '/System/Library/Fonts/Hiragino Sans GB.ttc'),
  ]) {
    await _font(f, [p]);
  }
  await _font('MaterialIcons', ['$flutterRoot/bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf']);
}

ModelTable? _table;
void _models() => ModelTable.current = _table ??= ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());

/// What the app's paperScope does, by the theme's name: Paper runs with no motion and bold text.
Widget _scope(BuildContext context, RappTheme theme, Widget child) => theme.name == 'paper'
    ? MediaQuery(data: MediaQuery.of(context).copyWith(disableAnimations: true, boldText: true), child: child)
    : child;

Future<void> _size(WidgetTester tester, Size size) async {
  await tester.binding.setSurfaceSize(size);
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(() async {
    tester.view.resetPhysicalSize();
    tester.view.resetDevicePixelRatio();
    await tester.binding.setSurfaceSize(null);
  });
}

/// The app's MaterialApp at [size] on [platform] (Mac text 13, a phone's 15), [home] in it, inside [paperShotKey].
Future<void> _app(WidgetTester tester, RappTheme theme, Size size, TargetPlatform platform, Widget home,
    {Widget Function(Widget child)? around}) async {
  await _size(tester, size);
  await tester.pumpWidget(RepaintBoundary(
    key: paperShotKey,
    child: MaterialApp(
      key: UniqueKey(),
      debugShowCheckedModeBanner: false,
      theme: themeDataFor(theme, textSize: platform == TargetPlatform.macOS ? 13 : 15, platform: platform),
      builder: (context, child) => _scope(context, theme, around == null ? child! : around(child!)),
      home: home,
    ),
  ));
}

/// Fixed steps, not pumpAndSettle: outside Paper the lamps, the working line and the art keep moving.
Future<void> _settle(WidgetTester tester) async {
  await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 200)));
  await tester.pump(const Duration(milliseconds: 600));
  await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 200)));
  await tester.pump(const Duration(milliseconds: 600));
}

Future<void> _flush() async {
  for (var i = 0; i < 6; i++) {
    await Future<void>.delayed(Duration.zero);
  }
}

/// [body] with [defaultTargetPlatform] as [p]; the override is gone again when it returns (a test must end
/// without one), so a later rebuild sees the test's own platform.
Future<void> _on(TargetPlatform p, Future<void> Function() body) async {
  debugDefaultTargetPlatformOverride = p;
  try {
    await body();
  } finally {
    debugDefaultTargetPlatformOverride = null;
  }
}

/// The theme is the saved pref too, as in the app: the terminal's colours and the theme dropdown go by it.
MainState _state(WidgetTester tester, HubTransport t, RappTheme theme, {FakeTermSessionPort? term}) {
  final tmp = Directory.systemTemp.createTempSync('paper_screens');
  Directory('${tmp.path}/local').createSync();
  File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"dev1"}');
  final s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs()..theme = theme, port: FakeSessionPort(), termPort: term);
  addTearDown(() {
    s.dispose();
    try {
      tmp.deleteSync(recursive: true);
    } catch (_) {}
  });
  return s;
}

// ---- devices and their terminals, as the hub says them ----

int get _now => DateTime.now().millisecondsSinceEpoch ~/ 1000;

Map<String, Object?> _term(String id, String name, String fg, String state,
        {Map<String, Object?>? ai, String? kind, String msg = '', int ago = 120, bool unread = false}) =>
    {
      'id': 'term:pty:$id', 'name': name, 'title': name, 'command': fg, 'fg': fg, 'panes': 1, 'attached': 0,
      'activity': _now - ago, 'dead': false, 'unread': unread, 'shell': false, 'reply': true,
      'ps': {'state': state, 'kind': ?kind, 'msg': msg, 'since': _now - ago, 'seq': 1},
      'ai': ?ai,
    };

Map<String, Object?> _ai(String prog, String model, [String? effort]) => {'prog': prog, 'model': model, 'effort': ?effort};

typedef _Device = ({String id, String name, String os, int headroom, List<Map<String, Object?>> terms});

List<_Device> _devices() => [
      (id: '900000001', name: '工作室 Mac', os: 'macos', headroom: 34, terms: [
        _term('a1', '审查登录改动', 'claude', 'working', ai: _ai('claude', 'claude-opus-5-5', 'high'), ago: 300),
        _term('a2', '官网文案', 'agy', 'blocked',
            ai: _ai('agy', 'gemini-4-neon-high'), kind: 'permission', msg: '要改 website/index.html 吗？', ago: 60),
        _term('a3', '修 CI', 'codex', 'working', ago: 900),
      ]),
      (id: '900000002', name: '家里的主机', os: 'linux', headroom: 72, terms: [
        _term('b1', '架构评审：同步层重写方案', 'claude', 'working', ai: _ai('claude', 'claude-fable-5-2', 'max'), ago: 1500),
        _term('b2', '查 API 文档', 'codex', 'idle', ai: _ai('codex', 'gpt-6.2-sol', 'medium'), ago: 2400),
        _term('b3', '批量改名', 'opencode', 'done',
            ai: _ai('opencode', 'deepseek/deepseek-v4.1-flash#low'), ago: 200, unread: true),
      ]),
      (id: '900000003', name: 'GPU 服务器', os: 'linux', headroom: 12, terms: [
        _term('c1', '训练日志', 'zsh', 'idle', ago: 3600),
        _term('c2', '整理笔记', 'claude', 'blocked',
            ai: _ai('claude', 'claude-haiku-5-5', 'medium'), kind: 'question', msg: '先合并还是先发版？', ago: 30),
      ]),
    ];

/// A hub over [devices]: their list, presence, route, terminals and load, as rapp-hub writes them; what it has not
/// is refused, not left waiting.
FakeTransport _hub(List<_Device> devices) {
  final t = FakeTransport();
  Map<String, Object?> terms(_Device d) => {
        'event': 'terms', 'id': d.id, 'path': 'lan', 'terms': d.terms,
        'hosts': [
          {
            'host': null,
            'launchers': ['Terminal'],
            'shells': [{'name': 'zsh', 'path': '/bin/zsh', 'default': true}],
          },
        ],
      };
  Map<String, Object?> load(_Device d) => {
        'event': 'load', 'id': d.id, 'at': _now, 'headroom': d.headroom, 'tightest': 'cpu', 'term': true,
        'items': {'cpu': {'busy': 100 - d.headroom}}, 'disks': const [], 'warnings': const [], 'history': const [],
      };
  _Device? of(Object? id) => devices.where((d) => d.id == id).firstOrNull;
  var sid = 0;
  t.onSend = (m) {
    final req = m['req'];
    void reply(Map<String, Object?> r) => t.emit({...r, 'req': ?req});
    final d = of(m['id']);
    switch (m['cmd']) {
      case 'hosts':
        reply({'event': 'hosts', 'hosts': [for (final d in devices) {'id': d.id, 'name': d.name, 'os': d.os}]});
        for (final d in devices) {
          t.emit({'event': 'presence', 'id': d.id, 'online': true});
          t.emit({'event': 'path', 'id': d.id, 'path': 'lan'});
          t.emit(terms(d));
          t.emit(load(d));
        }
      case 'apps' when d != null:
        reply({
          'event': 'apps', 'id': d.id, 'path': 'lan', 'apps': const [], 'os': d.os,
          'capabilities': {'graphical': false, 'applications': false},
        });
      case 'terms' when d != null:
        reply(terms(d));
      case 'load' when d != null:
        reply(load(d));
      case 'open':
        reply({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan'});
      default:
        if (req != null) reply({'event': 'error', 'error': '截图里没有这一项'});
    }
  };
  return t;
}

/// The state is made in the real zone, so the hub's events (and the timers they plan, such as a load going stale
/// in 20 s) run there: a fake timer still pending would fail the test that pumps this screen.
Future<MainState> _withDevices(WidgetTester tester, RappTheme theme) async {
  _models();
  late MainState s;
  await tester.runAsync(() async {
    s = _state(tester, _hub(_devices()), theme);
    await _flush();
    await s.hub!.refreshHosts();
    for (var i = 0; i < 3; i++) {
      await _flush();
    }
  });
  return s;
}

// ---- the screens ----

/// 全景: three devices and 本机, their terminals as cards (model marks of each tier and a ?, two waiting, several
/// working), the corner art.
Future<void> _overview(WidgetTester tester, RappTheme theme) => _on(TargetPlatform.macOS, () async {
      final s = await _withDevices(tester, theme);
      s.overview = true;
      await _app(tester, theme, const Size(1700, 1000), TargetPlatform.macOS,
          Scaffold(body: SizedBox.expand(child: Overview(state: s))));
      await _settle(tester);
    });

typedef _Card = ({String title, String prog, String status, String where, Lamp lamp, AiRun ai, bool host, int depth, bool working});

const _cardsShown = <_Card>[
  (title: '小明', prog: 'claude', status: '在干活', where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high'), host: true, depth: 0, working: true),
  (title: '审查登录改动', prog: 'claude', status: '在干活', where: 'rapp', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-sonnet-5-5', effort: 'high'), host: false, depth: 1, working: true),
  (title: '查 API 文档', prog: 'codex', status: '空闲', where: 'rapp', lamp: Lamp.idle,
    ai: AiRun(prog: 'codex', model: 'gpt-6.2-sol', effort: 'medium'), host: false, depth: 1, working: false),
  (title: '官网文案', prog: 'agy', status: '等确认', where: 'iTerm', lamp: Lamp.waiting,
    ai: AiRun(prog: 'agy', model: 'gemini-4-neon-high'), host: false, depth: 0, working: false),
  (title: '批量改名', prog: 'opencode', status: '空闲', where: 'Ghostty', lamp: Lamp.idle,
    ai: AiRun(prog: 'opencode', model: 'deepseek/deepseek-v4.1-flash#low'), host: false, depth: 0, working: false),
  (title: '架构评审：同步层重写方案', prog: 'claude', status: '在干活', where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'claude', model: 'claude-fable-5-2', effort: 'max'), host: false, depth: 0, working: true),
  (title: '修 CI', prog: 'codex', status: '在干活', where: 'Ghostty', lamp: Lamp.active,
    ai: AiRun(prog: 'codex'), host: false, depth: 0, working: true),
  (title: '整理笔记', prog: 'claude', status: '等你回答', where: 'Terminal', lamp: Lamp.waiting,
    ai: AiRun(prog: 'claude', model: 'claude-haiku-5-5', effort: 'medium'), host: false, depth: 0, working: false),
];

Widget _card(_Card c, RappTokens t, TextStyle? small) {
  final lines = cardLines(
    title: c.title,
    kind: CardKind.cli,
    program: c.prog,
    status: CardPart(c.status, c.lamp == Lamp.waiting ? CardTone.attention : CardTone.plain),
    where: c.where,
  );
  return SessionCard(
    frameKey: Key('paper-card-${c.title}'),
    lamp: c.lamp,
    title: c.title,
    second: CardSecondLine(lines, style: small),
    spoken: lines.spoken,
    menu: CardMenu(detail: CardDetail(lines: lines)),
    host: c.host ? const HostLook(deviceId: 'shot', name: '小明') : null,
    model: modelMarkOf(c.ai),
    border: rowBorder(c.lamp, t),
    backdrop: rowBackdrop(c.lamp, t),
    working: c.working ? const WorkingLine(strain: Strain.push, pace: Duration(seconds: 2)) : null,
  );
}

/// 卡片近景: the cards wider than on the wall (340), a Host and its 小弟, every tier, 贵 (MX), ? and two waiting; and
/// a legend of each mark.
Future<void> _cards(WidgetTester tester, RappTheme theme) async {
  _models();
  await _app(
    tester,
    theme,
    _mac,
    TargetPlatform.macOS,
    Scaffold(body: Builder(builder: (context) {
      final t = RappTokens.of(context);
      final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
      ModelMarkInfo mark(String prog, String? model, String? effort) =>
          markOf(AiRun(prog: prog, model: model, effort: effort), ModelTable.current);
      final legend = <(String, ModelMarkInfo)>[
        ('顶级', mark('claude', 'claude-fable-5-2', 'high')),
        ('强', mark('claude', 'claude-opus-5-5', 'high')),
        ('中', mark('claude', 'claude-sonnet-5-5', 'high')),
        ('轻', mark('claude', 'claude-haiku-5-5', 'medium')),
        ('MX', mark('claude', 'claude-opus-5-5', 'max')),
        ('读不到', mark('codex', null, null)),
        ('不认得', mark('agy', null, null)),
      ];
      Widget column(Iterable<_Card> cards) => SizedBox(
            width: 340 + termIndent,
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              for (final c in cards)
                Padding(padding: EdgeInsets.only(left: termIndent * c.depth, bottom: 8), child: _card(c, t, small)),
            ]),
          );
      return Container(
        color: t.bg,
        padding: const EdgeInsets.all(24),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Wrap(spacing: 8, runSpacing: 8, children: [
            for (final (word, m) in legend)
              Container(
                width: 130,
                height: 40,
                padding: const EdgeInsets.symmetric(horizontal: 8),
                decoration: t.panelBox(),
                child: Row(children: [Expanded(child: Text(word, style: small)), ModelMark(m)]),
              ),
          ]),
          const SizedBox(height: 24),
          Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
            column(_cardsShown.take(4)),
            const SizedBox(width: 32),
            column(_cardsShown.skip(4)),
          ]),
        ]),
      );
    })),
  );
  await _settle(tester);
}

String _sgr(String codes, String text) => '\x1b[${codes}m$text\x1b[0m';

const _colourNames = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white'];

/// What the terminal shows: a test run, git, the sixteen colours in words, bold, backgrounds and reverse video.
List<String> _termRows() {
  final prompt = '${_sgr('1;32', '➜')}  ${_sgr('1;36', 'rapp')}';
  return [
    '$prompt ${_sgr('1;34', 'git:(')}${_sgr('31', 'fix/sf-261213-10')}${_sgr('1;34', ')')} cargo test',
    '${_sgr('1;32', '   Compiling')} rapp-hub v0.15.214 (/Users/x/git/rapp/rust/hub)',
    '${_sgr('1;32', '    Finished')} test [unoptimized + debuginfo] target(s) in 4.21s',
    '     ${_sgr('1;32', 'Running')} unittests src/lib.rs',
    'test term::wire::screen_round_trip ... ${_sgr('32', 'ok')}',
    'test term::wire::history_order ... ${_sgr('32', 'ok')}',
    'test state::outbox::retries_once ... ${_sgr('1;31', 'FAILED')}',
    'test state::outbox::keeps_order ... ${_sgr('33', 'ignored')}',
    '',
    _sgr('1', 'failures:'),
    "    ${_sgr('31', "thread 'state::outbox::retries_once' panicked at src/outbox.rs:88:9")}",
    '    ${_sgr('2', 'note: run with RUST_BACKTRACE=1 to see a backtrace')}',
    '',
    'test result: ${_sgr('1;31', 'FAILED')}. ${_sgr('32', '41 passed')}; ${_sgr('31', '1 failed')}; ${_sgr('33', '1 ignored')}',
    '',
    '$prompt git status -s',
    ' ${_sgr('31', 'M')} gui/lib/ui/tokens.dart',
    '${_sgr('32', 'A')}  gui/test/ui/paper_screens.dart',
    '${_sgr('31', '??')} gui/test/ui/paper_shots_test.dart',
    '',
    '颜色   ${[for (var i = 0; i < 8; i++) _sgr('${30 + i}', _colourNames[i])].join(' ')}',
    '亮色   ${[for (var i = 0; i < 8; i++) _sgr('${90 + i}', 'br-${_colourNames[i]}')].join(' ')}',
    '粗体   ${_sgr('1', '这一段是粗体 bold')}  ${_sgr('1;31', '粗红')} ${_sgr('1;34', '粗蓝')} ${_sgr('1;32', '粗绿')}',
    '背景   ${_sgr('41;97', ' 红底白字 ')} ${_sgr('42;30', ' 绿底黑字 ')} ${_sgr('44;97', ' 蓝底白字 ')} ${_sgr('43;30', ' 黄底黑字 ')}',
    '反显   ${_sgr('7', ' 反显的一段 reverse ')}  ${_sgr('7;32', ' 绿色反显 ')}',
    '其他   ${_sgr('4', 'underline')}  ${_sgr('3', 'italic')}  ${_sgr('9', 'strike')}  ${_sgr('2', 'dim')}',
    '',
    '$prompt ',
  ];
}

/// 终端: a text terminal on the stage, fit to it, with coloured output.
Future<void> _terminal(WidgetTester tester, RappTheme theme) => _on(TargetPlatform.macOS, () async {
      final port = FakeTermSessionPort();
      final s = _state(tester, FakeTransport(), theme, term: port);
      final rows = _termRows();
      const height = 34;
      final model = TermModel()..expect('%3');
      model.apply(TermScreen(
        pane: '%3', rev: 1, cols: 110, rows: height, cx: 11, cy: rows.length - 1, cursor: true, alt: false,
        full: true, more: false, lines: [for (var i = 0; i < height; i++) (i, i < rows.length ? rows[i] : '')],
      ));
      port.seed(1, model: model);
      final session = RemoteSession(1, 'term')
        ..apply(WindowsEvent(1, [
          RemoteWindow(
            id: 3, parent: 0, kind: WindowKind.normal, title: 'zsh', rect: Rect.zero, titleBar: 0, resizable: false,
            focused: true, texture: null, visible: Rect.zero,
          ),
        ]));
      addTearDown(session.dispose);
      await _app(tester, theme, _mac, TargetPlatform.macOS,
          Scaffold(body: SizedBox.expand(child: TermStage(state: s, session: session, port: port))));
      await _settle(tester);
    });

/// The mock's model rows (host_models_matrix_shots_test.dart): every tier, two models in a cell, empty cells, a maker
/// the table does not know.
List<Map<String, dynamic>> _modelRows() => [
      {'vendor': 'anthropic', 'model': 'claude-fable-5-2', 'effort': 'H', 'tier': 'top'},
      {'vendor': 'anthropic', 'model': 'claude-opus-5-5', 'effort': 'XH', 'tier': 'strong'},
      {'vendor': 'anthropic', 'model': 'claude-opus-5-5', 'effort': 'H', 'tier': 'strong'},
      {'vendor': 'anthropic', 'model': 'claude-sonnet-5-5', 'effort': 'H', 'tier': 'mid'},
      {'vendor': 'anthropic', 'model': 'claude-haiku-5-5', 'effort': 'M', 'tier': 'light'},
      {'vendor': 'openai', 'model': 'gpt-6.2-astra', 'effort': 'H', 'tier': 'top'},
      {'vendor': 'openai', 'model': 'gpt-6.2-sol', 'effort': 'H', 'tier': 'strong'},
      {'vendor': 'openai', 'model': 'gpt-luna', 'effort': 'M', 'tier': 'light'},
      {'vendor': 'google', 'model': 'gemini-4-carbon', 'effort': 'H', 'tier': 'top'},
      {'vendor': 'google', 'model': 'gemini-4-neon', 'effort': 'H', 'tier': 'strong'},
      {'vendor': 'google', 'model': 'gemini-4-hydrogen', 'effort': 'H', 'tier': 'mid'},
      {'vendor': 'google', 'model': 'gemini-3.5-flash-lite', 'effort': 'M', 'tier': 'light'},
      {'vendor': 'deepseek', 'model': 'deepseek-v4-pro', 'effort': 'MX', 'tier': 'top'},
      {'vendor': 'deepseek', 'model': 'deepseek-v4.1-flash', 'effort': 'H', 'tier': 'mid'},
      {'vendor': 'qwen', 'model': 'qwen3-max', 'effort': 'H', 'tier': 'strong'},
    ];

/// Host 设置: the 模型 tab, the matrix of tiers by maker.
Future<void> _hostSettings(WidgetTester tester, RappTheme theme) async {
  _models();
  final link = FakeLink()..models = modelsFixture(rows: _modelRows(), confirmed: true);
  await _app(tester, theme, _mac, TargetPlatform.macOS, const HostSettingsPage('dev1'),
      around: (child) => HostProfilesScope(
            profiles: HostProfiles((id, tag) async => profile()),
            child: HostSettingsScope(link: link, child: child),
          ));
  for (var i = 0; i < 3; i++) {
    await tester.pump();
  }
  await tester.tap(find.byKey(const Key('host-tab-模型')));
  await tester.pump();
  await _settle(tester);
}

/// 侧栏: the sessions tab with three open sessions, 全局设置 unfolded and its theme dropdown open.
Future<void> _sidePanel(WidgetTester tester, RappTheme theme) => _on(TargetPlatform.macOS, () async {
      final s = await _withDevices(tester, theme);
      await tester.runAsync(() async {
        for (final (d, app) in [('900000001', 'term:pty:a1'), ('900000001', 'term:pty:a2'), ('900000002', 'term:pty:b1')]) {
          s.openOrSwitch(d, app, app);
          await _flush();
        }
      });
      await _app(
        tester,
        theme,
        _mac,
        TargetPlatform.macOS,
        Scaffold(body: Builder(builder: (context) {
          final t = RappTokens.of(context);
          return Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            SidePanel(state: s, devicesTab: const SizedBox()),
            Expanded(child: ColoredBox(color: t.bg)),
          ]);
        })),
      );
      await tester.pump();
      final dropdown = find.byKey(const Key('theme-dropdown'));
      if (dropdown.evaluate().isEmpty) {
        await tester.tap(find.byKey(const Key('settings-fold')));
        await tester.pump();
      }
      await tester.ensureVisible(dropdown);
      await tester.pump(const Duration(milliseconds: 300));
      await tester.tap(dropdown);
      await _settle(tester);
    });

/// 手机首页: one device's terminals, three waiting for you (one with its model, one a ?), two working, one done.
Future<void> _phoneHome(WidgetTester tester, RappTheme theme) => _on(TargetPlatform.iOS, () async {
      _models();
      final t = FakeTransport();
      t.emit({'event': 'hosts', 'hosts': [{'id': 'm1', 'name': '工作室 Mac'}]});
      await tester.runAsync(_flush);
      final s = _state(tester, t, theme);
      final nav = PhoneNav(s);
      addTearDown(nav.dispose);
      var sid = 0;
      t.onSend = (m) {
        if (m['cmd'] == 'open') {
          t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
        } else if (m['req'] is int) {
          t.emit({'event': 'error', 'req': m['req'], 'error': '截图里没有这一项'});
        }
      };
      await _app(tester, theme, _phone, TargetPlatform.iOS, Scaffold(body: HomeScreen(state: s, nav: nav)));
      await tester.runAsync(() async {
        t.emit({
          'event': 'terms', 'id': 'm1', 'path': 'lan', 'hosts': [],
          'terms': [
            _term('p1', '官网文案', 'claude', 'blocked',
                ai: _ai('claude', 'claude-opus-5-5', 'high'), kind: 'permission', msg: '要改 website/index.html 吗？', ago: 40),
            _term('p2', '修 CI', 'codex', 'blocked', kind: 'question', msg: '先重跑一次还是直接改？', ago: 90),
            _term('p3', '整理笔记', 'agy', 'blocked',
                ai: _ai('agy', 'gemini-4-neon-high'), kind: 'permission', msg: '可以删掉旧草稿吗？', ago: 300),
            _term('p4', '架构评审', 'claude', 'working', ai: _ai('claude', 'claude-fable-5-2', 'max'), ago: 1200),
            _term('p5', '查 API 文档', 'codex', 'working', ai: _ai('codex', 'gpt-6.2-sol', 'medium'), ago: 600),
            _term('p6', '批量改名', 'opencode', 'done',
                ai: _ai('opencode', 'deepseek/deepseek-v4.1-flash#low'), ago: 200, unread: true),
          ],
        });
        await _flush();
      });
      await tester.pump();
      await _settle(tester);
    });

/// 对话框: 「重新上岗」's question, open over a page.
Future<void> _dialog(WidgetTester tester, RappTheme theme) async {
  await _app(
    tester,
    theme,
    _mac,
    TargetPlatform.macOS,
    Scaffold(body: Builder(builder: (context) {
      final t = RappTokens.of(context);
      return Container(
        color: t.bg,
        alignment: Alignment.center,
        child: RappButton.primary(
          key: const Key('paper-open-dialog'),
          label: '重新上岗',
          onPressed: () => confirmHostRestart(context, '小明', '改登录页'),
        ),
      );
    })),
  );
  await tester.pump();
  await tester.tap(find.byKey(const Key('paper-open-dialog')));
  await _settle(tester);
}
