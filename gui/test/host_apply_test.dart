import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/ui/components_page.dart';

class _Comps extends ChangeNotifier implements ComponentsSource {
  final sets = <Map<String, dynamic>>[];
  @override
  String get deviceName => 'd';
  @override
  String? get deviceId => 'd';
  @override
  List<ComponentItem>? get items => null;
  @override
  bool get old => false;
  @override
  bool get offline => false;
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    sets.add({'config': config, 'rev': rev});
    return ComponentSet(ComponentItem(id: component, name: 'Host', config: config, rev: (rev ?? 0) + 1));
  }
}

HostSettingsDraft _draft() => HostSettingsDraft(
    {'dir': '/h', 'start': ['claude'], 'name': 'Host', 'patrol': true}, 3,
    {'every_minutes': 15, 'watch': ['STATUS.md'], 'profile': {'name': 'H', 'call': '峻哥'}}, 'r1',
    soul: {'file': 'SOUL.md', 'rev': 's1', 'levels': {'autonomy': 2}});

/// A device: what each host_set got, and what it answers (in turn; ok once they run out).
class _Device {
  final comps = _Comps();
  final sets = <Map>[];
  final setReplies = <Map<String, dynamic>>[];
  final applies = <List<String>>[];
  final applyReplies = <HostActResult>[];
  var rev = 1;

  Future<Map<String, dynamic>> hostSet(Map body) async {
    sets.add(body);
    if (setReplies.isNotEmpty) return setReplies.removeAt(0);
    if (body['soul'] case final Map s) return {'ok': true, 'soul': {'file': 'SOUL.md', 'rev': 's${++rev}', 'levels': s['levels']}};
    return {'ok': true, 'rev': 'r${++rev}'};
  }

  Future<HostActResult> apply(List<String> parts) async {
    applies.add(parts);
    return applyReplies.isNotEmpty ? applyReplies.removeAt(0) : const HostActResult(ok: true);
  }

  HostApply flow(HostSettingsDraft d) =>
      HostApply(write: () => writeDraft(d, comps: comps, hostSet: hostSet), apply: apply);
}

void main() {
  test('the parts a write names for host_act apply', () {
    final d = _draft();
    expect(d.snapshot().parts, isEmpty);
    d
      ..everyMinutes = 5
      ..call = '老板'
      ..setSoul('autonomy', 4)
      ..start = ['codex'];
    expect(d.snapshot().parts, ['call', 'soul', 'skills', 'start', 'harness', 'patrol']);
    final e = _draft()
      ..name = 'X'
      ..since = '2026-12-01'
      ..watch = ['A.md']
      ..patrol = false
      ..avatar = Uint8List.fromList([0x89, 0x50, 0x4e, 0x47]);
    expect(e.snapshot().parts, ['name', 'since', 'patrol', 'avatar']);
    // A component setting the Host does not read itself still asks the component to look again: no part.
    expect((_draft()..dir = '/other').snapshot().parts, isEmpty);
  });

  test('a host_act answer, and what it says', () {
    final r = HostActResult.from({'ok': true, 'act': 'apply', 'told': true, 'later': true, 'round': null});
    expect((r.ok, r.told, r.later, r.error), (true, true, true, null));
    expect(appliedText(r, const []), '已生效 · 已告诉 Host 重读 · 新的启动命令要重新上岗后才用上');
    expect(appliedText(const HostActResult(ok: true), const ['opencode.json 读不懂，没改']), '已生效。提醒：opencode.json 读不懂，没改');
    final no = HostActResult.from({'ok': false, 'act': 'apply', 'error': 'Host 的目录不见了'});
    expect((no.ok, no.error), (false, 'Host 的目录不见了'));
    final back = HostActResult.from({'ok': true, 'act': 'restart', 'term': 'term:pty:9', 'resumed': false, 'note': '没能接上原来的对话，开了新的'});
    expect(hostRestartedText('小明', back), '小明重新上岗了。没能接上原来的对话，开了新的');
    expect(hostRestartedText('小明', HostActResult.from({'ok': true, 'act': 'restart', 'resumed': true})), '小明重新上岗了，接着刚才的对话');
    expect(hostRestartQuestion('小明', null), '让小明重新上岗？它的终端会关掉再开，接着刚才的对话，用现在的设置。');
    expect(hostRestartQuestion('小明', hostBusyWord('working')), '让小明重新上岗？它的终端会关掉再开，接着刚才的对话，用现在的设置。它正在干活，会被打断。');
    expect(hostBusyWord('blocked'), '等你确认');
    expect(hostBusyWord('idle'), isNull);
  });

  test('asking host_act: refusals and no answer become results', () async {
    Future<Map<String, dynamic>> refuse(String why) => Future.error(Exception(why));
    final old = await askHostAct('apply', () => refuse('old version'));
    expect((old.ok, old.old), (true, true));
    expect(appliedText(old, const []), '写好了，$hostApplyOldText');
    final off = await askHostAct('apply', () => refuse('component_off'));
    expect((off.ok, appliedText(off, const [])), (true, '写好了，$hostApplyOffText'));
    final oldRestart = await askHostAct('restart', () => refuse('unknown op'));
    expect((oldRestart.ok, oldRestart.old, oldRestart.error), (false, true, hostActOldText));
    expect((await askHostAct('apply', () => refuse('offline'))).error, '这台设备不在线');
    // Only what an older rApp answers is an older rApp: a device that is not found did not take the 写入.
    final lost = await askHostAct('apply', () => refuse('unknown name'));
    expect((lost.ok, lost.old, lost.error), (false, false, '找不到这台设备'));
    expect((await askHostAct('apply', () => refuse('unknown cmd'))).old, isTrue);
    // No English reaches the page: the hub's and the service's words are said in the page's.
    final late0 = await askHostAct('restart', () => refuse('no reply'));
    expect(late0.error, '那台设备没及时回话，可能已经办了，过一会儿看看 Host 卡片');
    expect((await askHostAct('onboard', () => refuse('unsure'))).error, late0.error);
    expect((await askHostAct('onboard', () => refuse('service not running'))).error, '这台电脑的 rApp 服务没在运行');
    expect((await askHostAct('onboard', () => refuse('component_off'))).error, 'Host 已经下岗了');
    expect((await askHostAct('restart', () => refuse('broken pipe'))).error, '这台设备没办成（broken pipe）');
    expect(HostActResult.from({'ok': false, 'act': 'restart', 'error': 'no reply'}).error, late0.error);
    expect(HostActResult.from({'ok': false, 'act': 'restart', 'error': '终端没回来'}).error, '终端没回来');
    final never = Completer<Map<String, dynamic>>();
    final late = await askHostAct('apply', () => never.future, wait: Duration.zero);
    expect((late.ok, late.error), (false, hostActNoAnswer));
    expect(hostActWait('restart') > hostActWait('apply'), isTrue);
    // Past the 75 s the service gives another device, so that its reason, not the app's own, is said.
    expect(hostActWait('apply') > const Duration(seconds: 75), isTrue);
  });

  test('写入 then apply: the parts written, 已生效, no banner', () async {
    final dev = _Device();
    final d = _draft()
      ..everyMinutes = 5
      ..call = '老板';
    dev.applyReplies.add(const HostActResult(ok: true, told: true));
    final f = dev.flow(d);
    final out = await f.save(d);
    expect(dev.applies, [['call', 'patrol']]);
    expect((out.wrote, out.said), (true, '已生效 · 已告诉 Host 重读'));
    expect(f.problem, isNull);
    expect(d.changes, 0);
  });

  test('apply says it did not take: a banner with 重试 and 退回上次', () async {
    final dev = _Device();
    final d = _draft()..everyMinutes = 5;
    dev.applyReplies.add(const HostActResult(ok: false, error: 'Host 的目录不见了'));
    final f = dev.flow(d);
    final out = await f.save(d);
    expect((out.wrote, out.said), (true, null));
    expect((f.problem!.why, f.problem!.retry, f.problem!.back), ('没生效：Host 的目录不见了', true, true));
  });

  test('a part not written: banner names it; 重试 writes the same again and applies again', () async {
    final dev = _Device();
    final d = _draft()
      ..everyMinutes = 5
      ..setSoul('autonomy', 4);
    dev.setReplies.add({'ok': false, 'error': '磁盘满了'});
    final f = dev.flow(d);
    final out = await f.save(d);
    expect(out.wrote, isFalse);
    expect(f.problem!.why, '没生效：rapp-host.json 没写成：磁盘满了');
    expect(dev.applies, [['soul', 'patrol']], reason: 'what did go is applied');
    // The page's draft was thrown away meanwhile (还原): 重试 still writes this 写入's changes.
    d.revert();
    final again = await f.retry(d);
    expect(dev.sets.last, containsPair('set', {'every_minutes': 5}));
    expect(dev.sets.where((b) => b['soul'] != null), hasLength(1), reason: 'the soul went the first time');
    expect(dev.applies.last, ['soul', 'patrol']);
    expect((again.said, f.problem), ('已生效', null));
    expect(d.changes, 0);
  });

  test('退回上次 writes back what was there before and applies; then the banner goes', () async {
    final dev = _Device();
    final d = _draft()
      ..everyMinutes = 5
      ..call = '老板'
      ..setSoul('autonomy', 4);
    dev.applyReplies.add(const HostActResult(ok: false, error: '文字终端没有打开'));
    final f = dev.flow(d);
    await f.save(d);
    expect((d.everyMinutes, d.call, d.soulLevel('autonomy')), (5, '老板', 4));
    final out = await f.back(d);
    expect(dev.sets[dev.sets.length - 2], containsPair('set', {'every_minutes': 15, 'profile': {'name': 'H', 'call': '峻哥'}}));
    expect(dev.sets.last['soul'], {'rev': 's3', 'levels': {'autonomy': 2}});
    expect(dev.applies.last, ['call', 'soul', 'patrol']);
    expect((out.wrote, out.said, f.problem), (false, hostBackText, null));
    expect((d.everyMinutes, d.call, d.soulLevel('autonomy'), d.changes), (15, '峻哥', 2, 0));
  });

  test('退回 fails too: only the reason, no more buttons', () async {
    final dev = _Device();
    final d = _draft()..everyMinutes = 5;
    dev.applyReplies.addAll(const [HostActResult(ok: false, error: '巡检出错了，已经告诉 Host'), HostActResult(ok: false, error: '另一轮巡检正在跑，等一会儿再试')]);
    final f = dev.flow(d);
    await f.save(d);
    await f.back(d);
    expect((f.problem!.why, f.problem!.retry, f.problem!.back), ('没退回去：另一轮巡检正在跑，等一会儿再试', false, false));
  });

  test('the banner stays until a later write takes; a later failing one has its own 退回', () async {
    final dev = _Device();
    final d = _draft()..everyMinutes = 5;
    dev.applyReplies.add(const HostActResult(ok: false, error: '巡检出错了，已经告诉 Host'));
    final f = dev.flow(d);
    await f.save(d);
    expect(f.problem, isNotNull);
    d.everyMinutes = 10;
    dev.applyReplies.add(const HostActResult(ok: false, error: '巡检出错了，已经告诉 Host'));
    await f.save(d);
    expect(f.problem!.retry, isTrue);
    // 退回上次 goes to what was there before the latest 写入: 5.
    await f.back(d);
    expect(dev.sets.last, containsPair('set', {'every_minutes': 5}));
    d.everyMinutes = 30;
    await f.save(d);
    expect(f.problem, isNull);
  });

  test('a stale write is said as before, with no banner', () async {
    final dev = _Device();
    final d = _draft()..everyMinutes = 5;
    dev.setReplies.add({'ok': false, 'error': 'stale', 'rev': 'r9', 'config': {'every_minutes': 30}});
    final f = dev.flow(d);
    final out = await f.save(d);
    expect((out.wrote, out.said, f.problem), (false, hostStaleText, null));
  });

  test('立即上岗 / 重新上岗 on the page: 重试 only, and it runs the same again', () async {
    final dev = _Device();
    final f = dev.flow(_draft());
    var n = 0;
    final answers = [const HostActResult(ok: false, error: '终端没回来'), const HostActResult(ok: true, resumed: true)];
    String okText(HostActResult r) => hostRestartedText('小明', r);
    final first = await f.act(() async {
      n++;
      return answers.removeAt(0);
    }, okText);
    expect((first, f.actProblem!.why, f.actProblem!.retry, f.actProblem!.back, f.retryAsks), (null, '没生效：终端没回来', true, false, false));
    expect(f.problem, isNull);
    final again = await f.retryAct();
    expect((n, again, f.actProblem), (2, '小明重新上岗了，接着刚才的对话', null));
  });

  test('立即上岗 / 重新上岗 leave the 写入 banner and its 退回上次 as they are', () async {
    final dev = _Device();
    final d = _draft()..everyMinutes = 5;
    dev.applyReplies.add(const HostActResult(ok: false, error: 'Host 的目录不见了'));
    final f = dev.flow(d);
    await f.save(d);
    final wrote = f.problem!;
    expect((wrote.retry, wrote.back), (true, true));
    // One that takes: the 写入's banner stays.
    expect(await f.act(() async => const HostActResult(ok: true), (_) => '小明上岗了'), '小明上岗了');
    expect(identical(f.problem, wrote), isTrue);
    // One that does not: a banner of its own, 重试 asks again for 重新上岗.
    await f.act(() async => const HostActResult(ok: false, error: '终端没回来'), (_) => 'x', restart: true);
    expect((identical(f.problem, wrote), f.actProblem?.why, f.retryAsks), (true, '没生效：终端没回来', true));
  });
}
