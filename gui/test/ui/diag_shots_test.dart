// Pictures of 资源诊断 for a person to look at (SF-261211-01): not a check, skipped unless asked for with
//   flutter test test/ui/diag_shots_test.dart --dart-define=RAPP_SHOTS_DIR=<an existing directory>
// It loads the bundled JetBrains Mono and this Mac's Chinese fonts, so the text reads as in the app.
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/load_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/diag_sheet.dart';
import 'package:rapp/ui/load_row.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

const _dir = String.fromEnvironment('RAPP_SHOTS_DIR');
const run = '20261213-150000';
const gb = 1000000000;
int secs(DateTime t) => t.millisecondsSinceEpoch ~/ 1000;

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

Map<String, dynamic> readyShow({int? done}) => {
      'ok': true,
      'run': run,
      'tool': 'claude',
      'term': 't9',
      'state': 'ready',
      'summary': 'Host 的每小时备份一直在压缩整个目录，CPU 满了一刻钟；Xcode 的缓存占了 80 GB。',
      'plans': [
        {
          'n': 1, 'title': '暂停 Host 的每小时备份和日报', 'why': '备份每小时压缩一次整个目录，每次 CPU 满一刻钟；日报紧跟着又读一遍。',
          'effect': '备份和日报停掉，要用时到 Host 设置里打开', 'kind': 'pause_host_cron', 'jobs': ['backup', 'daily'],
          'runnable': true, 'sig': 'sig1', 'done': ?done,
          'detail': [
            {'id': 'backup', 'name': '每小时备份', 'when': '每 1 小时', 'on': true},
            {'id': 'daily', 'name': '日报', 'when': '每天 09:00', 'on': true},
          ],
        },
        {
          'n': 2, 'title': '清掉 Xcode 的 DerivedData', 'why': '占了 80 GB，磁盘只剩 6%', 'effect': '下次编译慢一些', 'kind': 'advice',
          'steps': 'rm -rf ~/Library/Developer/Xcode/DerivedData', 'runnable': false,
        },
        {
          'n': 3, 'title': '让 Docker Desktop 少占内存', 'why': 'Docker 的虚拟机固定拿走 12 GB 内存',
          'effect': '容器可能跑得慢一些', 'kind': 'advice',
          'steps': '打开 Docker Desktop → Settings → Resources，把 Memory 调到 6 GB，点 Apply & restart', 'runnable': false,
        },
      ],
    };

final _log = {
  'ok': true,
  'records': [
    {
      'ts': secs(DateTime(2026, 12, 13, 15, 10)), 'run': run, 'plan': 1, 'title': '暂停 Host 的每小时备份和日报',
      'kind': 'pause_host_cron', 'jobs': ['backup', 'daily'], 'paused': ['backup'], 'skipped': ['daily'], 'ok': true,
      'by': {'via': 'app'},
    },
    {
      'ts': secs(DateTime(2026, 12, 12, 21, 42)), 'run': '20261212-213000', 'plan': 2, 'title': '暂停 Host 的周报',
      'kind': 'pause_host_cron', 'jobs': ['weekly'], 'paused': [], 'ok': false, 'error': '方案刚改过，再看一眼',
      'by': {'via': 'remote', 'name': 'iPad'},
    },
    {
      'ts': secs(DateTime(2026, 12, 11, 9, 3)), 'run': '20261211-085500', 'plan': 1, 'title': '暂停 Host 的夜间整理',
      'kind': 'pause_host_cron', 'jobs': ['tidy'], 'paused': ['tidy'], 'ok': true, 'by': {'via': 'cli'},
    },
  ],
};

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
      final img = await b.toImage(pixelRatio: 2);
      final data = await img.toByteData(format: ui.ImageByteFormat.png);
      File('$_dir/$name.png').writeAsBytesSync(data!.buffer.asUint8List());
    });
  }

  Widget app(Widget home) => RepaintBoundary(
        key: const Key('shot'),
        child: MaterialApp(
          debugShowCheckedModeBanner: false,
          theme: themeDataFor(RappTheme.matrix),
          home: Scaffold(body: home),
        ),
      );

  Future<void> size(WidgetTester tester, Size s) async {
    tester.view.physicalSize = s;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
  }

  Future<void> pumps(WidgetTester tester, [int n = 6]) async {
    for (var i = 0; i < n; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
  }

  /// The panel over a page, answering [answer].
  Future<void> panel(WidgetTester tester, Map<String, dynamic> Function(Map<String, dynamic>) answer) async {
    await size(tester, const Size(900, 820));
    await tester.pumpWidget(app(Builder(
      builder: (c) => Center(
        child: TextButton(
          key: const Key('opener'),
          onPressed: () => showDialog<void>(
            context: c,
            builder: (_) => DiagSheet(
              name: 'Mac mini',
              ask: (b) async => answer(b),
              now: () => DateTime(2026, 12, 13, 15, 12),
            ),
          ),
          child: const Text('open'),
        ),
      ),
    )));
    await tester.tap(find.byKey(const Key('opener')));
    await pumps(tester);
  }

  testWidgets('waiting', skip: skip != null, (tester) async {
    await panel(tester, (b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'claude'},
          _ => b['run'] == null ? {'ok': true, 'state': 'none'} : {'ok': true, 'run': run, 'state': 'waiting'},
        });
    await shot(tester, '1-waiting');
    await tester.tap(find.byKey(const Key('diag-close')));
    await pumps(tester);
  });

  for (final done in [false, true]) {
    testWidgets('ready ($done)', skip: skip != null, (tester) async {
      await panel(tester, (b) => switch (b['act']) {
            'start' => {'ok': true, 'run': run, 'tool': 'claude'},
            _ => b['run'] == null
                ? {'ok': true, 'state': 'none'}
                : readyShow(done: done ? secs(DateTime(2026, 12, 13, 15, 10)) : null),
          });
      await shot(tester, done ? '3-ready-done' : '2-ready');
      if (!done) {
        await tester.tap(find.byKey(const Key('diag-apply-1')));
        await pumps(tester);
        await shot(tester, '4-confirm');
        await tester.tap(find.byKey(const Key('diag-confirm-cancel')));
        await pumps(tester);
      }
      await tester.tap(find.byKey(const Key('diag-close')));
      await pumps(tester);
    });
  }

  testWidgets('bad', skip: skip != null, (tester) async {
    await panel(tester, (b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'claude'},
          _ => b['run'] == null
              ? {'ok': true, 'state': 'none'}
              : {'ok': true, 'run': run, 'state': 'bad', 'why': '第 3 个方案的 jobs 里有 "backup!"，不是合法的任务 id'},
        });
    await shot(tester, '5-bad');
    await tester.tap(find.byKey(const Key('diag-close')));
    await pumps(tester);
  });

  testWidgets('refused', skip: skip != null, (tester) async {
    await panel(tester, (b) => switch (b['act']) {
          'start' => {'ok': false, 'error': 'no_tool'},
          _ => {'ok': true, 'state': 'none'},
        });
    await shot(tester, '6-no-tool');
    await tester.tap(find.byKey(const Key('diag-close')));
    await pumps(tester);
  });

  testWidgets('prompt and log', skip: skip != null, (tester) async {
    await panel(tester, (b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'claude'},
          'prompt_get' => {
              'ok': true,
              'text': '这台电脑最近很忙，或者磁盘快满了。\n\n请找出原因：\n- 看哪些进程一直占着 CPU 和内存\n- 看哪些目录最大、最近长得最快\n- 看 Host 的定时任务是不是在这时候跑\n\n'
                  '每个方案写清楚：为什么、做了以后会怎样。能用暂停定时任务解决的，优先写成那一种。',
              'path': '/Users/x/rapp/diag/PROMPT.md',
              'default': false,
            },
          'log' => _log,
          _ => b['run'] == null ? {'ok': true, 'state': 'none'} : readyShow(),
        });
    await tester.tap(find.byKey(const Key('diag-prompt')));
    await pumps(tester);
    await shot(tester, '7-prompt');
    await tester.tap(find.byKey(const Key('diag-prompt-cancel')));
    await pumps(tester);
    await tester.tap(find.byKey(const Key('diag-log')));
    await pumps(tester);
    await shot(tester, '8-log');
    await tester.tap(find.byKey(const Key('diag-log-close')));
    await pumps(tester);
    await tester.tap(find.byKey(const Key('diag-close')));
    await pumps(tester);
  });

  testWidgets('需要你 with 找原因', skip: skip != null, (tester) async {
    await size(tester, const Size(900, 520));
    final tmp = Directory.systemTemp.createTempSync('diag_shots');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'Mac mini', 'os': 'macos'},
        {'id': 'm2', 'name': 'NAS', 'os': 'linux'},
      ],
    });
    await tester.runAsync(() => Future<void>.delayed(Duration.zero));
    var now = DateTime(2026, 12, 13, 15, 12);
    final s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now);
    addTearDown(s.dispose);
    t.onSend = (m) {
      if (m['req'] is int) t.emit({'event': 'error', 'req': m['req'], 'error': 'test'});
    };
    Map<String, dynamic> load(String id, List<(String, String, String)> w) => {
          'event': 'load', 'id': id, 'at': secs(now), 'headroom': 8, 'tightest': 'cpu', 'term': true,
          'items': {'cpu': {'pct': 97.0}},
          'disks': [{'mount': '/', 'total': 500 * gb, 'avail': 30 * gb, 'level': 'warn', 'paths': []}],
          'warnings': [for (final (item, level, text) in w) {'item': item, 'level': level, 'text': text}],
          'history': [],
        };
    t.emit(load('m1', [('cpu', 'danger', 'CPU 一直满着（97%）'), ('disk:/', 'warn', '磁盘只剩 30 GB（/，剩 6%）'), ('heat', 'warn', '很热')]));
    t.emit(load('m2', [('cpu', 'warn', 'CPU 一直很忙（85%）')]));
    await tester.runAsync(() => Future<void>.delayed(Duration.zero));
    await tester.pumpWidget(app(Align(
      alignment: Alignment.topRight,
      child: Padding(padding: const EdgeInsets.all(8), child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
    )));
    s.toggleCorner(Corner.needs);
    await pumps(tester);
    await shot(tester, '9-needs');
    s.closeCorner();
    await pumps(tester);
    await tester.pumpWidget(const SizedBox());
    // Let the loads go stale, so their timer has run before the test ends.
    now = now.add(const Duration(seconds: 30));
    await tester.pump(const Duration(seconds: 30));
  });

  testWidgets('余力 detail with 找原因', skip: skip != null, (tester) async {
    await size(tester, const Size(520, 480));
    final l = DeviceLoad.fromJson({
      'at': 1764100000, 'headroom': 12, 'tightest': 'cpu', 'term': true,
      'items': {
        'cpu': {'pct': 96.0, 'cores': 10, 'load1': 11.5},
        'mem': {'total': 32 * 1073741824, 'avail': 3 * 1073741824, 'swap_used': 2 * 1073741824, 'pressure': 'warn'},
        'heat': {'level': 'serious'},
      },
      'disks': [
        {
          'mount': '/', 'total': 500 * gb, 'avail': 30 * gb, 'level': 'warn',
          'paths': [
            {'kind': 'home', 'path': '/Users/x'},
            {'kind': 'term', 'path': '/Users/x/git/rapp', 'term': 't1'},
          ],
        },
      ],
      'warnings': [
        {'item': 'cpu', 'level': 'danger', 'text': 'CPU 一直满着'},
        {'item': 'disk:/', 'level': 'warn', 'text': '磁盘只剩 6%'},
      ],
      'history': [
        for (var i = 0; i < 40; i++) {'at': 1764100000 - 5 * (39 - i), 'cpu': 60.0 + i, 'mem': 0.8, 'heat': 2, 'disk': 0.06},
      ],
    });
    await tester.pumpWidget(app(Align(
      alignment: Alignment.topLeft,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: SizedBox(width: 380, child: LoadDetail(load: l, onDiagnose: () {})),
      ),
    )));
    await pumps(tester);
    await shot(tester, '10-load-detail');
  });
}
