// The report of a past card (canvas spec §10.1, plan C C11–C13, U20): the record's own words, its links, no way into
// the terminal.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_controller.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/canvas/canvas_report.dart';
import 'package:rapp/canvas/live.dart';
import 'package:rapp/view/reader.dart' show openView;
import 'package:rapp/view/show_copy.dart' show ViewFile;

import '../ui/helpers.dart';
import 'page_rig.dart';

const session = '462920235/term:pty:1797150900T02';

/// 12-13 18:20 local time.
final at = DateTime(2026, 12, 13, 18, 20).millisecondsSinceEpoch ~/ 1000;

Map<String, Object?> record() => {
      'id': 'r1',
      'title': 'Windows 门禁跑通',
      'kind': 'delivery',
      'state': 'done',
      'text': 'check-windows.ps1 全部通过，用时 14 分钟。',
      'at': at,
      'layer': 'project',
      'by': {'device': '462920235', 'who': 'host', 'name': 'Windows 上的 Host'},
      'ref': {'session': session, 'commit': '3cf4f2801234', 'file': 'docs/a.md', 'url': 'https://ci.example.com/7731'},
    };

CanvasReport reportOf(Map<String, Object?>? r) => CanvasReport(
      node: 'c1/r/r1',
      record: r,
      card: {
        'id': 'c1/r/r1',
        'type': 'text',
        'text': '**Windows 门禁跑通**',
        'rapp': {
          'v': 1,
          'role': 'card',
          'frame': 'c1',
          'record': 'r1',
          'data': {'title': 'Windows 门禁跑通', 'at': at},
          'style': {'tone': 'ok'},
          'ref': {'session': session},
        },
      },
    );

void main() {
  const kinds = {
    'delivery': '交付', 'milestone': '里程碑', 'item': '工作项', 'gate': '验收', 'defect': '缺陷', 'testrun': '测试',
    'alert': '告警', 'deploy': '部署', 'action': '处置', 'message': '消息', 'recovery': '恢复', 'risk': '风险',
    'metric': '指标', 'slo': 'SLO',
  };
  const states = {
    'done': '完成', 'blocked': '卡住了', 'planned': '计划中', 'hit': '达成', 'missed': '没赶上', 'todo': '待办',
    'doing': '进行中', 'review': '评审', 'pass': '通过', 'fail': '没通过', 'waived': '豁免', 'open': '未解决',
    'fixed': '已修复', 'closed': '已关闭', 'passed': '通过', 'failed': '没通过', 'mitigating': '处理中', 'ok': '正常',
    'warn': '要留意', 'breach': '超标',
  };

  test('report words: known kinds and states in Chinese, unknown as they are', () {
    expect(kindWord('delivery'), '交付');
    expect(kindWord('testrun'), '测试');
    expect(stateWord('blocked'), '卡住了');
    expect(stateWord('breach'), '超标');
    expect(kindWord('x-ticket'), 'x-ticket');
    expect(stateWord(''), '');
    for (final e in kinds.entries) {
      expect(kindWord(e.key), e.value, reason: e.key);
      if (e.key != 'slo') expect(kindWord(e.key), isNot(e.key));
    }
    for (final e in states.entries) {
      expect(stateWord(e.key), e.value, reason: e.key);
      expect(stateWord(e.key), isNot(e.key));
    }
  });

  Future<void> pumpReport(WidgetTester t, PageRig r, CanvasReport report, {bool computer = false}) async {
    await t.binding.setSurfaceSize(const Size(420, 1000));
    addTearDown(() => t.binding.setSurfaceSize(null));
    await t.pumpWidget(wrap(SizedBox(
      width: 420,
      height: 1000,
      child: CanvasReportView(
        report: report,
        controller: r.controller,
        dataRoot: r.dir.path,
        computer: computer,
        onClose: () {},
      ),
    )));
  }

  testWidgets('report shows the record and no way into the terminal', (t) async {
    final r = PageRig();
    await r.open(t);
    r.link.up.add('462920235');
    await pumpReport(t, r, reportOf(record()));
    for (final words in [
      'Windows 门禁跑通',
      '交付',
      '完成',
      'check-windows.ps1 全部通过，用时 14 分钟。',
      'Windows 上的 Host',
      '462920235 的设备名 · 1797150900T02',
      '已经结束',
      '3cf4f280',
      '在阅读页打开 ›',
      '在浏览器打开 ›',
      'docs/a.md',
      'https://ci.example.com/7731',
    ]) {
      expect(find.text(words), findsOneWidget, reason: words);
    }
    expect(find.textContaining('12-13 18:20'), findsOneWidget);
    for (final words in ['进入', '进终端', '切到']) {
      expect(find.textContaining(words), findsNothing, reason: words);
    }

    r.lives[session] = const CanvasLive(state: 'working', name: 'gate', word: '在干活', device: 'win');
    await pumpReport(t, r, reportOf(record()));
    expect(find.text('还开着'), findsOneWidget);
    expect(find.textContaining('进终端'), findsNothing);

    r.lives.clear();
    r.link.up.remove('462920235');
    await pumpReport(t, r, reportOf(record()));
    expect(find.text('设备不在线'), findsOneWidget);

    // A computer has no reader page: the file opens in the viewer.
    await pumpReport(t, r, reportOf(record()), computer: true);
    expect(find.text('打开 ›'), findsOneWidget);
    expect(find.text('在阅读页打开 ›'), findsNothing);
    await r.down(t);
  });

  testWidgets('a personal record, an unknown word, who did it without a name, no session', (t) async {
    final r = PageRig();
    await r.open(t);
    final rec = record()
      ..['layer'] = 'personal'
      ..['kind'] = 'x-ticket'
      ..['until'] = at + 3600
      ..['by'] = {'who': 'program'}
      ..remove('ref');
    await pumpReport(t, r, reportOf(rec));
    expect(find.text('个人'), findsOneWidget);
    expect(find.text('x-ticket'), findsOneWidget);
    expect(find.text('程序'), findsOneWidget);
    expect(find.textContaining('18:20 到 '), findsOneWidget);
    expect(find.text('会话'), findsNothing);
    expect(find.text('提交'), findsNothing);
    await r.down(t);
  });

  testWidgets('a record no longer there: the card\'s title and time only', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpReport(t, r, reportOf(null));
    expect(find.text('Windows 门禁跑通'), findsOneWidget);
    expect(find.textContaining('12-13 18:20'), findsOneWidget);
    expect(find.text('谁做的'), findsNothing);
    expect(find.text('会话'), findsNothing);
    await r.down(t);
  });

  testWidgets('commit copies the whole hash', (t) async {
    final r = PageRig();
    await r.open(t);
    await pumpReport(t, r, reportOf(record()));
    await t.tap(find.byKey(const Key('canvas-copy-commit')));
    await t.pump();
    expect(r.copied, ['3cf4f2801234']);
    expect(r.said.last, '已复制');
    await r.down(t);
  });

  testWidgets('file opens through project_file', (t) async {
    final r = PageRig();
    await r.open(t);
    final opened = <ViewFile>[];
    canvasOpenView = (context, f) async => opened.add(f);
    addTearDown(() => canvasOpenView = openView);
    await pumpReport(t, r, reportOf(record()));

    /// Taps the file and lets the disk answer (each step of writing it is one real round trip).
    Future<void> tapFile() async {
      final before = opened.length + r.said.length;
      await t.tap(find.byKey(const Key('canvas-open-file')));
      for (var i = 0; i < 200 && opened.length + r.said.length == before; i++) {
        await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
        await t.pump();
      }
    }

    await tapFile();
    expect(r.link.of('projectFile').single.args, ['d1', 'p', 'docs/a.md']);
    expect(r.said, isEmpty);
    expect(opened.single.path, endsWith('files/from/d1/project/p/docs/a.md'));
    expect(opened.single.source, 'docs/a.md');

    r.link.projectFileFail = const CanvasFail('outside');
    await tapFile();
    expect(opened, hasLength(1));
    expect(r.said.last, '这个文件不在项目里，不能取');

    // The report closed while the file was on its way: nothing opens, and the person is told.
    r.link.projectFileFail = null;
    await t.tap(find.byKey(const Key('canvas-open-file')));
    await t.pumpWidget(const SizedBox());
    for (var i = 0; i < 200 && r.said.length == 1; i++) {
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
      await t.pump();
    }
    expect(opened, hasLength(1));
    expect(r.said.last, '汇报关了，文件没有打开');
    await r.down(t);
  });

  test('a file that cannot be had is said in plain words', () {
    expect(fetchFailWords('offline', 'mini-mac'), 'mini-mac 不在线，取不到这个文件');
    expect(fetchFailWords('not_found', 'mini-mac'), '仓库里没有这个文件');
    expect(fetchFailWords('outside', 'mini-mac'), '这个文件不在项目里，不能取');
    expect(fetchFailWords('too_big', 'mini-mac'), '文件太大，超过 768 KB');
    expect(fetchFailWords('unsupported', 'mini-mac'), 'mini-mac 上的 rApp 版本旧，取不到文件');
    expect(fetchFailWords('no_dir', 'mini-mac'), '没取到这个文件');
    expect(fetchFailWords('offline', null), '有仓库的设备不在线，取不到这个文件');
    expect(fetchFailWords('unsupported', null), '有仓库的设备上的 rApp 版本旧，取不到文件');
  });

  test('times as the page writes them', () {
    final now = DateTime(2026, 12, 14, 9, 40);
    int s(DateTime d) => d.millisecondsSinceEpoch ~/ 1000;
    expect(canvasTime(s(DateTime(2026, 12, 14, 1, 20)), now), '01:20');
    expect(canvasTime(s(DateTime(2026, 12, 13, 18, 20)), now), '12-13 18:20');
    expect(canvasTime(s(DateTime(2025, 12, 13, 18, 20)), now), '2025-12-13 18:20');
  });
}
