// Host roles and the maze (host roles and maze spec §2, §11): the words in English, 中文 and 日本語; the service's
// `maze_awake_*` codes in the app's language, its own Chinese for a code the app does not know.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/service/service_l10n.dart';
import 'package:rapp/l10n/service/service_words.dart';
import 'package:rapp/l10n/ui_a/ui_a_l10n.dart';

void main() {
  UiAL10n ui(String l) => lookupUiAL10n(Locale(l));
  ServiceL10n svc(String l) => lookupServiceL10n(Locale(l));

  test('every maze word has a value in every language', () {
    for (final l in ['en', 'zh', 'ja']) {
      final w = ui(l);
      final words = [
        w.hostRolesHead, w.hostRolePm, w.hostRolePmNone, w.hostRoleGardener, w.hostRoleGardenerNow('Taichi Mori', 'MacBook'),
        w.hostRolesPlainNote, w.hostRoleSwitchConfirm('Taichi Mori', 'MacBook'), w.hostRolePmOffConfirm(2), w.hostMazeHead,
        w.hostMazeQuota, w.hostMazeQuotaStop(30), w.hostMazeQuotaOff, w.hostMazeNap, w.hostMazeNapDesc(20),
        w.hostMazeDream('22:00', '10:00'), w.hostMazeDreamAuto, w.hostMazeAwake('x'), w.hostMazeCanEnter, w.hostMazeLocked,
        w.hostMazeDetailsBudget('7.4M', '24.8M', 30), w.hostMazeDetailsSleep('01:10', '08:40'),
        w.hostMazeDetailsChecks('72', '41%', 3), w.hostTagPm, w.hostTagGardener,
      ];
      for (final s in words) {
        expect(s.trim(), isNotEmpty, reason: l);
      }
      for (final code in ['maze_awake_load', 'maze_awake_sub', 'maze_awake_quota', 'maze_awake_terms', 'maze_awake_center']) {
        expect(serviceWord(svc(l), code, {'n': 3, 'pct': 12}), isNotNull, reason: '$l $code');
      }
    }
  });

  test('the words the spec gives', () {
    expect(ui('en').hostMazeQuotaStop(30), '30% of daily budget');
    expect(ui('zh').hostMazeQuotaStop(30), '日预算 30%');
    expect(ui('en').hostMazeAwake('3 terminals are working'), startsWith('Awake now:'));
    expect(ui('zh').hostMazeAwake('3 个终端在干活'), startsWith('现在醒着：'));
    expect(ui('zh').hostMazeLocked, '担任项目经理或畅想家后才能进迷宫');
    expect(ui('zh').hostRolesPlainNote, '都不担任就是普通 Host，不进迷宫');
    expect(ui('zh').hostMazeNapDesc(20), '空闲 20 分钟后');
    expect(ui('zh').hostMazeDream('22:00', '10:00'), '梦境时段 22:00–10:00');
    expect(ui('zh').hostMazeCanEnter, '现在可以进迷宫');
    expect(ui('zh').hostRoleGardenerNow('Taichi Mori', 'MacBook'), '现在是 Taichi Mori · MacBook，打开就换成这一台');
    expect(ui('zh').hostMazeDetailsBudget('7.4M', '24.8M', 30), '今晚约 7.4M token（上周日均 24.8M × 30%）');
    expect(ui('zh').hostMazeDetailsSleep('01:10', '08:40'), '近 14 天你大约 01:10 睡、08:40 起');
    expect(ui('en').hostRolesHead, 'Roles');
    expect(ui('en').hostRoleGardener, 'Gardener');
    expect(ui('en').hostMazeHead, 'The Maze');
    expect(ui('en').hostMazeNap, 'Nap');
    expect(ui('en').hostMazeQuota, 'Quota');
    expect(ui('en').hostMazeNapDesc(1), 'After 1 idle minute');
    expect(ui('en').hostMazeNapDesc(20), 'After 20 idle minutes');
    expect(ui('zh').hostRolePmNoProjects, '还没有项目');
    expect(ui('en').hostRolePmNoProjects, 'No projects yet');
    expect(ui('zh').hostRolePmMoveConfirm('rapp（Taichi Mori · MacBook）'), '这些项目会换成这台管：rapp（Taichi Mori · MacBook）');
    expect(ui('zh').hostMazeDetailsLeft('6.2M', '1.2M'), '今天的额度还剩约 6.2M token（已用 1.2M）');
    expect(ui('zh').hostMazeDetailsLeftYes, '今天的额度还有');
    expect(ui('zh').hostMazeDetailsLeftNo, '今天的额度用完了');
    expect(ui('zh').hostMazeDetailsBudgetShare('7.4M', '24.8M', 30), '这一份额度约 7.4M token（上周日均 24.8M × 30%）');
    for (final l in ['en', 'ja']) {
      for (final s in [ui(l).hostRolePmMoveConfirm('x'), ui(l).hostMazeDetailsLeft('1', '2'), ui(l).hostMazeDetailsLeftYes, ui(l).hostMazeDetailsLeftNo, ui(l).hostMazeDetailsBudgetShare('1', '2', 3)]) {
        expect(s.trim(), isNotEmpty, reason: l);
      }
    }
    expect(ui('ja').hostRolesHead, '役割');
    expect(ui('ja').hostMazeHead, '迷宮');
  });

  test('awake reasons from the service in the app language', () {
    expect(serviceWord(svc('zh'), 'maze_awake_terms', {'n': 3}), '3 个终端在干活');
    expect(serviceWord(svc('en'), 'maze_awake_terms', {'n': 3}), '3 terminals are working');
    expect(serviceWord(svc('en'), 'maze_awake_terms', {'n': 1}), '1 terminal is working');
    expect(serviceWord(svc('zh'), 'maze_awake_load', {'n': 31}), contains('31'));
    expect(serviceWord(svc('en'), 'maze_awake_load', {'n': 31}), 'Headroom is only 31');
    expect(ui('en').hostMazeDetailsChecks('72', '41%', 3), 'Headroom 72 · Plan left 41% · Busy terminals 3');
    expect(serviceWord(svc('en'), 'maze_awake_sub', {'pct': 12}), contains('12%'));
    expect(serviceWord(svc('zh'), 'maze_awake_center', const {}), '读不到中心服务');
    // A code from a newer service: the service's own Chinese is what the page shows (serviceWord says null).
    expect(serviceWord(svc('en'), 'maze_awake_robot', const {}), isNull);
  });
}
