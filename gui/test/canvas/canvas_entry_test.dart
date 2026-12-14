// The ways into a project's canvas (plan C C14): what the 画布 block and the phone home's rows say.
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_entry.dart';
import 'package:rapp/canvas/canvas_index.dart';

void main() {
  final now = DateTime(2026, 12, 14, 9, 30);
  final at = DateTime(2026, 12, 14, 1, 20).millisecondsSinceEpoch ~/ 1000;
  const files = ['canvas/进度.canvas', 'canvas/发布.canvas'];

  CanvasSummary of(SummaryState state, {List<String> canvases = files, int frames = 3, int? latest}) =>
      CanvasSummary(project: 'p', state: state, device: 'd1', canvases: canvases, frames: frames, latest: latest);

  test('block words follow the summary', () {
    final rows = <(CanvasSummary?, String?, String, String)>[
      (of(SummaryState.ready, latest: at), null, '进度', '3 个图 · 最新 01:20'),
      (of(SummaryState.ready), null, '进度', '3 个图'),
      (of(SummaryState.none, canvases: const []), null, '还没有', '点开看怎么建'),
      (of(SummaryState.noRepo, canvases: const []), null, '画布', '找不到仓库'),
      (of(SummaryState.offline), null, '进度', '有仓库的设备不在线'),
      (of(SummaryState.offline, canvases: const []), null, '画布', '有仓库的设备不在线'),
      (of(SummaryState.loading, canvases: const []), null, '画布', ''),
      (null, null, '画布', ''),
      (of(SummaryState.ready, latest: at), '发布', '发布', '在独立窗口里'),
    ];
    for (final (s, away, value, sub) in rows) {
      final w = canvasEntryWords(s, now: now, away: away);
      expect((w.value, w.sub), (value, sub), reason: '${s?.state} away=$away');
    }
  });

  test('a time on another day has its date', () {
    final before = DateTime(2026, 12, 13, 23, 5).millisecondsSinceEpoch ~/ 1000;
    expect(canvasReadyLine(of(SummaryState.ready, frames: 1, latest: before), now), '1 个图 · 最新 12-13 23:05');
  });
}
