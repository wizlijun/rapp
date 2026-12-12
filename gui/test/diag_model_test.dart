import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/diag_model.dart';

void main() {
  int secs(DateTime t) => t.millisecondsSinceEpoch ~/ 1000;

  group('DiagRun', () {
    test('show ready: summary, plans, runnable with sig, done', () {
      final done = DateTime(2026, 12, 13, 15, 10);
      final r = DiagRun.fromJson({
        'ok': true,
        'run': '20261213-150000',
        'tool': 'claude',
        'term': 'term:pty:9',
        'state': 'ready',
        'summary': '  备份每小时压缩整个目录  ',
        'plans': [
          {
            'n': 1, 'title': '暂停备份', 'why': 'CPU 满', 'effect': '备份停掉', 'kind': 'pause_host_cron',
            'jobs': ['backup', 'daily'], 'runnable': true, 'sig': 'abcd1234abcd1234', 'done': secs(done),
          },
          {'n': 2, 'title': '清 DerivedData', 'kind': 'advice', 'steps': 'rm -rf ~/Library/Developer/Xcode/DerivedData'},
          {'n': 3, 'title': '', 'kind': 'advice'},
          'not a plan',
        ],
      });
      expect(r.ok, isTrue);
      expect(r.state, DiagState.ready);
      expect(r.at, DateTime(2026, 12, 13, 15));
      expect(r.summary, '备份每小时压缩整个目录');
      expect(r.name, diagTermName, reason: 'no name said: the plain one');
      expect(DiagRun.fromJson({'ok': true, 'run': '20261213-150000', 'name': '资源诊断 20261213-150000'}).name, '资源诊断 20261213-150000');
      expect(r.plans.map((p) => p.n), [1, 2]);
      final p = r.plans.first;
      expect(p.pause, isTrue);
      expect(p.runnable, isTrue);
      expect(p.sig, 'abcd1234abcd1234');
      expect(p.jobs.map((j) => j.id), ['backup', 'daily']);
      // With `detail` (design A14): names, and which are off already.
      final d = DiagPlan.fromJson({
        'title': 't', 'kind': 'pause_host_cron', 'jobs': ['backup', 'daily'],
        'detail': [
          {'id': 'backup', 'name': '每小时备份', 'when': '每 1 小时', 'on': true},
          {'id': 'daily', 'name': '日报', 'on': false},
          {'name': 'no id'},
        ],
      }, 0);
      expect(d.jobs, [const DiagJob('backup', name: '每小时备份'), const DiagJob('daily', name: '日报', off: true)]);
      expect(p.done, done);
      expect(r.plans[1].pause, isFalse);
      expect(r.plans[1].steps, startsWith('rm -rf'));
    });

    test('missing and odd fields do not throw', () {
      final r = DiagRun.fromJson({
        'ok': true,
        'state': 42,
        'run': 7,
        'plans': {'n': 1},
        'at': 'yesterday',
      });
      expect(r.ok, isTrue);
      expect(r.plans, isEmpty);
      expect(r.at, isNull);
      expect(DiagRun.fromJson(null).ok, isFalse);
      expect(DiagRun.fromJson(const {}).state, DiagState.none);
      final p = DiagPlan.fromJson({'title': 'x', 'jobs': [1, null, {'id': 'a', 'name': 'A', 'enabled': false}], 'runnable': true}, 4);
      expect(p.n, 5);
      expect(p.runnable, isFalse, reason: 'runnable without a sig cannot be applied');
      expect(p.jobs, [const DiagJob('a', name: 'A', off: true)]);
      expect(p.kind, 'advice');
    });

    test('a start answer waits; reusable while waiting or with a plan left, under 30 minutes', () {
      final r = DiagRun.fromJson({'ok': true, 'run': '20261213-150000', 'term': 't', 'tool': 'codex', 'dir': '/x'});
      expect(r.state, DiagState.waiting);
      expect(r.reusable(DateTime(2026, 12, 13, 15, 29)), isTrue);
      expect(r.reusable(DateTime(2026, 12, 13, 15, 31)), isFalse);
      final ready = DiagRun.fromJson({'ok': true, 'run': '20261213-150000', 'state': 'ready'});
      expect(ready.reusable(DateTime(2026, 12, 13, 15, 1)), isFalse);
      // Ready with a plan rApp can carry out and has not (A35): shown again, not a new run.
      Map<String, dynamic> plan({Object? done, bool runnable = true, String kind = 'pause_host_cron'}) =>
          {'n': 1, 'title': '暂停备份', 'kind': kind, 'jobs': ['backup'], 'runnable': runnable, 'sig': 's', 'done': ?done};
      DiagRun readyWith(Map<String, dynamic> p) =>
          DiagRun.fromJson({'ok': true, 'run': '20261213-150000', 'state': 'ready', 'plans': [p]});
      expect(readyWith(plan()).hasPending, isTrue);
      expect(readyWith(plan()).reusable(DateTime(2026, 12, 13, 15, 29)), isTrue);
      expect(readyWith(plan()).reusable(DateTime(2026, 12, 13, 15, 31)), isFalse);
      expect(readyWith(plan(done: secs(DateTime(2026, 12, 13, 15, 5)))).reusable(DateTime(2026, 12, 13, 15, 10)), isFalse);
      expect(readyWith(plan(runnable: false)).reusable(DateTime(2026, 12, 13, 15, 10)), isFalse);
      expect(readyWith(plan(kind: 'advice')).reusable(DateTime(2026, 12, 13, 15, 10)), isFalse);
      final bad = DiagRun.fromJson({'ok': true, 'run': '20261213-150000', 'state': 'bad'});
      expect(bad.reusable(DateTime(2026, 12, 13, 15, 1)), isFalse);
      // An `at` the device gives wins over the run's number.
      final at = DiagRun.fromJson({'ok': true, 'run': '20261213-150000', 'state': 'waiting', 'at': '2026-12-13T14:00:00'});
      expect(at.reusable(DateTime(2026, 12, 13, 15, 1)), isFalse);
    });

    test('bad keeps its why; a refusal its words', () {
      final b = DiagRun.fromJson({'ok': true, 'run': '20261213-150000', 'state': 'bad', 'why': '不是 JSON'});
      expect(b.state, DiagState.bad);
      expect(b.why, '不是 JSON');
      expect(DiagRun.fromJson({'ok': false, 'error': 'no_tool'}).error, diagNoToolText);
      expect(DiagRun.fromJson({'ok': false, 'error': 'not_supported'}).error, diagNotSupportedText);
      // With a space: another device that does not take this one as holding its key (forward.rs), not 「only macOS」.
      expect(DiagRun.fromJson({'ok': false, 'error': 'not supported'}).error, diagNotTrustedText);
      expect(diagWhy('not trusted'), diagNotTrustedText);
      expect(diagWhy('name taken'), '这台设备上已经有一个同名的终端，过一会儿再试');
      expect(DiagRun.fromJson({'ok': false, 'error': 'unknown op'}).error, diagOldText);
      expect(DiagRun.fromJson({'ok': false, 'error': 'unknown cmd'}).error, diagOldText);
      expect(DiagRun.fromJson({'ok': false, 'error': 'old version'}).error, diagOldText);
      expect(DiagRun.fromJson({'ok': false, 'error': '方案刚改过，再看一眼'}).error, '方案刚改过，再看一眼');
      expect(diagWhy('HubException: unknown op'), diagOldText);
      expect(diagWhy(null), '没办成');
    });
  });

  test('tool names', () {
    expect(diagToolName('claude'), 'Claude Code');
    expect(diagToolName('/opt/homebrew/bin/codex'), 'Codex');
    expect(diagToolName('opencode'), 'OpenCode');
    expect(diagToolName('agy'), 'Antigravity');
    expect(diagToolName('aider'), 'aider');
    expect(diagToolName(null), 'AI 工具');
  });

  test('times: seconds, milliseconds, ISO, junk', () {
    final t = DateTime(2026, 12, 13, 15, 4, 5);
    expect(diagTime(secs(t)), t);
    expect(diagTime(t.millisecondsSinceEpoch), t);
    expect(diagTime('${secs(t)}'), t);
    expect(diagTime(t.toUtc().toIso8601String()), t);
    expect(diagTime('x'), isNull);
    expect(diagTime(0), isNull);
    expect(diagHm(t), '15:04');
    expect(diagMdHm(t), '12-13 15:04');
  });

  test('records: newest first as given, what they stopped, who pressed', () {
    final rs = DiagRecord.listFrom([
      {
        'ts': secs(DateTime(2026, 12, 13, 15, 10)), 'run': '20261213-150000', 'plan': 1, 'title': '暂停备份',
        'kind': 'pause_host_cron', 'jobs': ['backup', 'daily'], 'paused': ['backup'], 'skipped': ['daily'], 'ok': true,
        'by': {'via': 'app'},
      },
      {'ts': 'bad', 'plan': 2, 'ok': false, 'error': '方案刚改过，再看一眼', 'by': {'via': 'remote', 'name': 'iPad'}},
      {'jobs': ['x'], 'by': {'via': 'cli'}},
      3,
    ]);
    expect(rs, hasLength(3));
    expect(rs[0].at, DateTime(2026, 12, 13, 15, 10));
    expect(rs[0].what, '停了：backup；本来就停着：daily');
    expect(rs[0].why, isNull);
    expect(rs[0].by.word, '在 rApp 里点的');
    expect(rs[1].at, isNull);
    expect(rs[1].why, '方案刚改过，再看一眼');
    expect(rs[1].by.word, '从 iPad 点的');
    expect(rs[2].what, '定时任务：x');
    expect(rs[2].by.word, '在命令行确认的');
    expect(DiagRecord.listFrom(null), isEmpty);
  });

  test('prompt', () {
    final p = DiagPrompt.fromJson({'ok': true, 'text': '我的', 'path': '/d/diag/PROMPT.md', 'default': false});
    expect((p.ok, p.text, p.path, p.isDefault), (true, '我的', '/d/diag/PROMPT.md', false));
    expect(DiagPrompt.fromJson({'ok': true, 'text': 'x', 'default': true}).isDefault, isTrue);
    expect(DiagPrompt.fromJson({'ok': true, 'text': 'x', 'default': 'x'}).isDefault, isFalse);
    expect(DiagPrompt.fromJson({'ok': false, 'error': 'unknown op'}).error, diagOldText);
    expect(DiagPrompt.fromJson({'ok': true}).text, '');
  });

  test('job words', () {
    expect(const DiagJob('backup', name: '每小时备份').word, '每小时备份（backup）');
    expect(const DiagJob('backup').word, 'backup');
  });
}
