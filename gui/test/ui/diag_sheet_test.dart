import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/diag_model.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/diag_sheet.dart';

import 'helpers.dart';

const run = '20261213-150000';
int secs(DateTime t) => t.millisecondsSinceEpoch ~/ 1000;

/// A device's `diag`: every ask kept; [answer] says what it answers.
class FakeDiag {
  FakeDiag(this.answer);
  Map<String, dynamic> Function(Map<String, dynamic> body) answer;
  final asks = <Map<String, dynamic>>[];
  Future<Map<String, dynamic>> call(Map<String, dynamic> b) async {
    asks.add(b);
    return answer(b);
  }

  List<String> get acts => [for (final a in asks) '${a['act']}'];
  int count(String act) => acts.where((a) => a == act).length;
}

/// [names]: the pause plan says its jobs' names (`detail`).
Map<String, dynamic> readyShow({int? done, bool names = true}) => {
      'ok': true,
      'run': run,
      'tool': 'claude',
      'term': 't9',
      'state': 'ready',
      'summary': 'Host 的每小时备份在压缩整个目录，CPU 一直满着',
      'plans': [
        {
          'n': 1, 'title': '暂停 Host 的每小时备份', 'why': '备份每小时压缩一次整个目录，CPU 满一刻钟',
          'effect': '备份停掉，要用时到 Host 设置里打开', 'kind': 'pause_host_cron', 'jobs': ['backup', 'daily'],
          'runnable': true, 'sig': 'sig1', 'done': ?done,
          if (names)
            'detail': [
              {'id': 'backup', 'name': '每小时备份', 'when': '每 1 小时', 'on': true},
              {'id': 'daily', 'name': '日报', 'when': '每天 09:00', 'on': true},
            ],
        },
        {
          'n': 2, 'title': '清掉 Xcode 的 DerivedData', 'why': '占了 80 GB', 'effect': '下次编译慢一些', 'kind': 'advice',
          'steps': 'rm -rf ~/Library/Developer/Xcode/DerivedData', 'runnable': false,
        },
        {
          'n': 3, 'title': '暂停 Host 的周报', 'why': '周报很慢', 'effect': '周报停掉', 'kind': 'pause_host_cron',
          'jobs': ['weekly'], 'runnable': false, 'note': '定时任务里没有 weekly',
        },
      ],
    };

void main() {
  late DateTime now;

  setUp(() => now = DateTime(2026, 12, 13, 15, 5));

  /// Opens the panel as a dialog over a page (as the app does).
  Future<void> open(WidgetTester tester, FakeDiag f) async {
    tester.view.physicalSize = const Size(1000, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(Builder(
      builder: (c) => TextButton(
        key: const Key('opener'),
        onPressed: () => showDialog<void>(
          context: c,
          builder: (_) => DiagSheet(name: 'mini', ask: f.call, now: () => now),
        ),
        child: const Text('open'),
      ),
    )));
    await tester.tap(find.byKey(const Key('opener')));
    for (var i = 0; i < 5; i++) {
      await tester.pump();
    }
  }

  Future<void> settle(WidgetTester tester) async {
    for (var i = 0; i < 5; i++) {
      await tester.pump();
    }
  }

  Future<void> close(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('diag-close')));
    await settle(tester);
    await tester.pump(const Duration(seconds: 1));
  }

  testWidgets('start, wait, look until ready, 执行 with a confirmation, 已执行 and the record', (tester) async {
    var ready = false;
    final applied = <Map<String, dynamic>>[];
    final doneAt = secs(DateTime(2026, 12, 13, 15, 10));
    final f = FakeDiag((b) {
      switch (b['act']) {
        case 'show' when b['run'] == null:
          return {'ok': true, 'state': 'none'};
        case 'start':
          return {'ok': true, 'run': run, 'term': 't9', 'name': '资源诊断 $run', 'tool': 'claude', 'dir': '/d/diag/$run'};
        case 'show':
          return ready ? readyShow(done: applied.isEmpty ? null : doneAt) : {'ok': true, 'run': run, 'state': 'waiting'};
        case 'apply':
          applied.add(b);
          return {
            'ok': true,
            'record': {'ts': doneAt, 'run': run, 'plan': 1, 'ok': true},
          };
        case 'log':
          return {
            'ok': true,
            'records': [
              {
                'ts': doneAt, 'run': run, 'plan': 1, 'title': '暂停 Host 的每小时备份', 'kind': 'pause_host_cron',
                'jobs': ['backup', 'daily'], 'paused': ['backup', 'daily'], 'skipped': [], 'ok': true, 'by': {'via': 'app'},
              },
              {
                'ts': doneAt - 60, 'run': run, 'plan': 1, 'title': '暂停 Host 的每小时备份', 'ok': false,
                'error': '方案刚改过，再看一眼', 'by': {'via': 'remote', 'name': 'iPad'},
              },
            ],
          };
      }
      return {'ok': false, 'error': 'unknown op'};
    });
    await open(tester, f);
    expect(find.text('资源诊断 · mini'), findsOneWidget);
    expect(f.acts, ['show', 'start', 'show']);
    expect(f.asks.last, {'act': 'show', 'run': run});
    expect(tester.widget<Text>(find.byKey(const Key('diag-waiting'))).data,
        '已在 mini 上开了终端「资源诊断 $run」，Claude Code 正在分析。方案写好后会出现在这里。');

    // Every 5 s while it waits.
    await tester.pump(const Duration(seconds: 5));
    await settle(tester);
    expect(f.count('show'), 3);
    ready = true;
    await tester.pump(const Duration(seconds: 5));
    await settle(tester);
    expect(f.count('show'), 4);
    expect(find.byKey(const Key('diag-waiting')), findsNothing);
    expect(find.text('Host 的每小时备份在压缩整个目录，CPU 一直满着'), findsOneWidget);
    expect(find.text('暂停 Host 的每小时备份'), findsOneWidget);
    expect(find.text('做了以后：备份停掉，要用时到 Host 设置里打开'), findsOneWidget);
    expect(find.byKey(const Key('diag-apply-1')), findsOneWidget);
    // Advice: marked, with its steps; no button.
    expect(find.byKey(const Key('diag-advice-2')), findsOneWidget);
    expect(find.text('建议 · rApp 不会替你做'), findsOneWidget);
    expect(find.text('rm -rf ~/Library/Developer/Xcode/DerivedData'), findsOneWidget);
    expect(find.byKey(const Key('diag-apply-2')), findsNothing);
    // A pause that cannot be carried out: why, and no button.
    expect(find.text('定时任务里没有 weekly'), findsOneWidget);
    expect(find.byKey(const Key('diag-apply-3')), findsNothing);
    // Ready: no more looks.
    await tester.pump(const Duration(seconds: 15));
    await settle(tester);
    expect(f.count('show'), 4);

    // 执行 → the confirmation, cancelled: nothing sent.
    await tester.tap(find.byKey(const Key('diag-apply-1')));
    await settle(tester);
    expect(find.byKey(const Key('diag-confirm')), findsOneWidget);
    expect(tester.widget<Text>(find.byKey(const Key('diag-confirm-text'))).data,
        '会暂停 Host 的定时任务：每小时备份（backup）、日报（daily）。\n以后要恢复，到 Host 设置里打开。');
    await tester.tap(find.byKey(const Key('diag-confirm-cancel')));
    await settle(tester);
    expect(applied, isEmpty);
    expect(find.byKey(const Key('diag-apply-1')), findsOneWidget);

    // …and confirmed: `apply` with what was seen.
    await tester.tap(find.byKey(const Key('diag-apply-1')));
    await settle(tester);
    await tester.tap(find.byKey(const Key('diag-confirm-ok')));
    await settle(tester);
    expect(applied, [
      {'act': 'apply', 'run': run, 'plan': 1, 'sig': 'sig1', 'via': 'app'},
    ]);
    expect(find.byKey(const Key('diag-apply-1')), findsNothing);
    expect(find.text('已执行 · 15:10'), findsOneWidget);
    expect(f.acts.last, 'show', reason: 'looked again after it was done');

    // 执行记录.
    await tester.tap(find.byKey(const Key('diag-log')));
    await settle(tester);
    expect(find.text('12-13 15:10 · 暂停 Host 的每小时备份'), findsOneWidget);
    expect(find.text('停了：backup、daily'), findsOneWidget);
    expect(find.text('在 rApp 里点的'), findsOneWidget);
    expect(find.text('成功'), findsOneWidget);
    expect(find.text('没成'), findsOneWidget);
    expect(find.text('方案刚改过，再看一眼'), findsOneWidget);
    expect(find.text('从 iPad 点的'), findsOneWidget);
    await tester.tap(find.byKey(const Key('diag-log-close')));
    await settle(tester);
    await close(tester);
  });

  testWidgets('closing the panel stops looking', (tester) async {
    final f = FakeDiag((b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'codex'},
          _ => b['run'] == null ? {'ok': true, 'state': 'none'} : {'ok': true, 'run': run, 'state': 'waiting'},
        });
    await open(tester, f);
    expect(find.textContaining('Codex 正在分析'), findsOneWidget);
    await close(tester);
    final n = f.asks.length;
    await tester.pump(const Duration(seconds: 30));
    expect(f.asks.length, n);
  });

  testWidgets('a run still waiting from under 30 minutes ago is shown again, not started anew', (tester) async {
    final f = FakeDiag((b) => switch (b['act']) {
          'start' => {'ok': true, 'run': '20261213-152000', 'tool': 'claude'},
          _ => {'ok': true, 'run': b['run'] ?? run, 'state': 'waiting', 'tool': 'opencode'},
        });
    now = DateTime(2026, 12, 13, 15, 29);
    await open(tester, f);
    expect(f.acts, ['show']);
    expect(find.textContaining('OpenCode 正在分析'), findsOneWidget);
    await tester.pump(const Duration(seconds: 5));
    await settle(tester);
    expect(f.asks.last, {'act': 'show', 'run': run});
    await close(tester);

    // Past 30 minutes: a new one.
    f.asks.clear();
    now = DateTime(2026, 12, 13, 15, 31);
    await open(tester, f);
    expect(f.acts, ['show', 'start', 'show']);
    expect(f.asks.last, {'act': 'show', 'run': '20261213-152000'});
    await close(tester);
  });

  testWidgets('ready with a plan not carried out, under 30 minutes: shown again; all done: a new one', (tester) async {
    int? done;
    final f = FakeDiag((b) => switch (b['act']) {
          'start' => {'ok': true, 'run': '20261213-152000', 'tool': 'claude'},
          _ => b['run'] == '20261213-152000' ? {'ok': true, 'run': '20261213-152000', 'state': 'waiting'} : readyShow(done: done),
        });
    now = DateTime(2026, 12, 13, 15, 20);
    await open(tester, f);
    expect(f.acts, ['show'], reason: 'the plans written while the panel was closed are not lost');
    expect(find.byKey(const Key('diag-apply-1')), findsOneWidget);
    await tester.pump(const Duration(seconds: 15));
    await settle(tester);
    expect(f.acts, ['show'], reason: 'ready: not looked at again');
    await close(tester);

    // Its plan carried out: a new run.
    f.asks.clear();
    done = secs(DateTime(2026, 12, 13, 15, 10));
    await open(tester, f);
    expect(f.acts, ['show', 'start', 'show']);
    await close(tester);

    // 再分析一次 starts a new one while a plan is left.
    f.asks.clear();
    done = null;
    await open(tester, f);
    expect(f.acts, ['show']);
    await tester.tap(find.byKey(const Key('diag-again')));
    await settle(tester);
    expect(f.acts, ['show', 'start', 'show']);
    await close(tester);
  });

  testWidgets('再分析一次 drops the answer of a look still out', (tester) async {
    final looks = <Completer<Map<String, dynamic>>>[];
    final starts = <Completer<Map<String, dynamic>>>[];
    final acts = <Map<String, dynamic>>[];
    Future<Map<String, dynamic>> ask(Map<String, dynamic> b) {
      acts.add(b);
      if (b['act'] == 'start') return (starts..add(Completer())).last.future;
      if (b['run'] == null) return Future.value({'ok': true, 'run': run, 'state': 'waiting', 'tool': 'claude'});
      return (looks..add(Completer())).last.future;
    }

    tester.view.physicalSize = const Size(1000, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    now = DateTime(2026, 12, 13, 15, 1);
    await tester.pumpWidget(wrap(DiagSheet(name: 'mini', ask: ask, now: () => now)));
    await settle(tester);
    expect(find.byKey(const Key('diag-waiting')), findsOneWidget);
    // A look goes out and does not come back yet.
    await tester.pump(const Duration(seconds: 5));
    await settle(tester);
    expect(looks, hasLength(1));
    await tester.tap(find.byKey(const Key('diag-again')));
    await settle(tester);
    expect(starts, hasLength(1));
    expect(find.text('正在开始…'), findsOneWidget);
    // The old look comes back now: dropped; still starting, and no looks on a timer.
    looks.first.complete({'ok': true, 'run': run, 'state': 'waiting', 'tool': 'claude'});
    await settle(tester);
    expect(find.text('正在开始…'), findsOneWidget);
    expect(find.byKey(const Key('diag-waiting')), findsNothing);
    await tester.pump(const Duration(seconds: 15));
    await settle(tester);
    expect(looks, hasLength(1), reason: 'no polling restarted by the late answer');
    // The new run: shown, and looked at at once.
    starts.first.complete({'ok': true, 'run': '20261213-150100', 'tool': 'codex'});
    await settle(tester);
    expect(find.textContaining('Codex 正在分析'), findsOneWidget);
    expect(looks, hasLength(2));
    expect(acts.last, {'act': 'show', 'run': '20261213-150100'});
    looks.last.complete({'ok': true, 'run': '20261213-150100', 'state': 'waiting'});
    await settle(tester);
    await tester.pumpWidget(const SizedBox());
  });

  testWidgets('再分析一次 starts a new one even while one waits', (tester) async {
    var n = 0;
    final f = FakeDiag((b) => switch (b['act']) {
          'start' => {'ok': true, 'run': '20261213-15000${++n}', 'tool': 'claude'},
          _ => {'ok': true, 'run': b['run'] ?? run, 'state': 'waiting'},
        });
    now = DateTime(2026, 12, 13, 15, 1);
    await open(tester, f);
    expect(f.count('start'), 0);
    await tester.tap(find.byKey(const Key('diag-again')));
    await settle(tester);
    expect(f.count('start'), 1);
    expect(f.asks.last, {'act': 'show', 'run': '20261213-150001'});
    await close(tester);
  });

  testWidgets('plans it cannot read: why', (tester) async {
    final f = FakeDiag((b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'claude'},
          _ => b['run'] == null
              ? {'ok': true, 'state': 'none'}
              : {'ok': true, 'run': run, 'state': 'bad', 'why': 'plans.json 不是 JSON'},
        });
    await open(tester, f);
    expect(find.text('AI 写的方案 rApp 读不懂：plans.json 不是 JSON'), findsOneWidget);
    await close(tester);
  });

  for (final (what, answer, words, footer) in [
    ('no tool', {'act': 'start', 'error': 'no_tool'}, diagNoToolText, true),
    ('not macOS', {'act': 'show', 'error': 'not_supported'}, diagNotSupportedText, false),
    ('old version', {'act': 'show', 'error': 'unknown op'}, diagOldText, false),
    ('old service', {'act': 'show', 'error': 'unknown cmd'}, diagOldText, false),
    // `not supported` with a space: not trusted by that device (not 「only macOS」): the buttons stay.
    ('not key-trusted', {'act': 'show', 'error': 'not supported'}, diagNotTrustedText, true),
    ('name taken', {'act': 'start', 'error': 'name taken'}, '这台设备上已经有一个同名的终端，过一会儿再试', true),
    ('other', {'act': 'start', 'error': '终端没开起来'}, '终端没开起来', true),
  ]) {
    testWidgets('refused ($what): in words', (tester) async {
      final f = FakeDiag((b) => b['act'] == answer['act']
          ? {'ok': false, 'error': answer['error']}
          : {'ok': true, 'state': 'none'});
      await open(tester, f);
      expect(tester.widget<Text>(find.byKey(const Key('diag-error'))).data, words);
      expect(find.byKey(const Key('diag-again')), footer ? findsOneWidget : findsNothing);
      await close(tester);
    });
  }

  testWidgets('apply refused: why, and the button stays', (tester) async {
    final f = FakeDiag((b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'claude'},
          'apply' => {'ok': false, 'error': '方案刚改过，再看一眼'},
          _ => b['run'] == null ? {'ok': true, 'state': 'none'} : readyShow(names: false),
        });
    await open(tester, f);
    await tester.tap(find.byKey(const Key('diag-apply-1')));
    await settle(tester);
    // No names: the ids alone.
    expect(tester.widget<Text>(find.byKey(const Key('diag-confirm-text'))).data,
        '会暂停 Host 的定时任务：backup、daily。\n以后要恢复，到 Host 设置里打开。');
    await tester.tap(find.byKey(const Key('diag-confirm-ok')));
    await settle(tester);
    expect(find.text('没执行成：方案刚改过，再看一眼'), findsOneWidget);
    expect(find.byKey(const Key('diag-apply-1')), findsOneWidget);
    await close(tester);
  });

  testWidgets('改提示词: save; 恢复默认 writes the default at once; cancel writes nothing', (tester) async {
    var isDefault = false;
    var text = '我的提示词';
    final f = FakeDiag((b) {
      switch (b['act']) {
        case 'start':
          return {'ok': true, 'run': run, 'tool': 'claude'};
        case 'prompt_get':
          return {'ok': true, 'text': text, 'path': '/d/diag/PROMPT.md', 'default': isDefault};
        case 'prompt_set':
          isDefault = b['text'] == '';
          text = isDefault ? '默认提示词' : b['text'] as String;
          return {'ok': true, 'text': text, 'path': '/d/diag/PROMPT.md', 'default': isDefault};
      }
      return b['run'] == null ? {'ok': true, 'state': 'none'} : readyShow();
    });
    await open(tester, f);
    await tester.tap(find.byKey(const Key('diag-prompt')));
    await settle(tester);
    expect(f.asks.last, {'act': 'prompt_get'});
    expect(find.text('我的提示词'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('diag-prompt-text')), '新的提示词');
    await tester.tap(find.byKey(const Key('diag-prompt-save')));
    await settle(tester);
    expect(f.asks.last, {'act': 'prompt_set', 'text': '新的提示词'});
    expect(find.byKey(const Key('diag-prompt-dialog')), findsNothing);
    expect(find.text('提示词改好了，下次分析时用上'), findsOneWidget);

    // 恢复默认: written at once, shown in the box; it cannot be pressed again.
    await tester.tap(find.byKey(const Key('diag-prompt')));
    await settle(tester);
    expect(find.text('新的提示词'), findsOneWidget);
    await tester.tap(find.byKey(const Key('diag-prompt-default')));
    await settle(tester);
    expect(f.asks.last, {'act': 'prompt_set', 'text': ''});
    expect(find.text('默认提示词'), findsOneWidget);
    expect(find.text('已换回默认'), findsOneWidget);
    expect(tester.widget<RappButton>(find.byKey(const Key('diag-prompt-default'))).onPressed, isNull);
    await tester.tap(find.byKey(const Key('diag-prompt-cancel')));
    await settle(tester);
    expect(find.byKey(const Key('diag-prompt-dialog')), findsNothing);

    // Opened and cancelled: nothing written.
    await tester.tap(find.byKey(const Key('diag-prompt')));
    await settle(tester);
    final n = f.asks.length;
    await tester.tap(find.byKey(const Key('diag-prompt-cancel')));
    await settle(tester);
    expect(f.asks.length, n);
    await close(tester);
  });

  testWidgets('执行记录 empty, and refused', (tester) async {
    var refuse = false;
    final f = FakeDiag((b) => switch (b['act']) {
          'start' => {'ok': true, 'run': run, 'tool': 'claude'},
          'log' => refuse ? {'ok': false, 'error': 'offline'} : {'ok': true, 'records': []},
          _ => b['run'] == null ? {'ok': true, 'state': 'none'} : readyShow(),
        });
    await open(tester, f);
    await tester.tap(find.byKey(const Key('diag-log')));
    await settle(tester);
    expect(find.text('还没有执行过方案'), findsOneWidget);
    await tester.tap(find.byKey(const Key('diag-log-close')));
    await settle(tester);
    refuse = true;
    await tester.tap(find.byKey(const Key('diag-log')));
    await settle(tester);
    expect(find.text('这台设备不在线'), findsOneWidget);
    await tester.tap(find.byKey(const Key('diag-log-close')));
    await settle(tester);
    await close(tester);
  });

  test('the confirmation text', () {
    expect(diagPauseText(const [DiagJob('a', name: '甲'), DiagJob('b', off: true)]),
        '会暂停 Host 的定时任务：甲（a）。\n已经停着的不用动：b。\n以后要恢复，到 Host 设置里打开。');
  });
}
