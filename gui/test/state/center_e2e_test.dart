// Against a real rapp-center (sync spec §7.0): set RAPP_CENTER_E2E to its address, e.g.
//   rapp-center --port 18911 --data /tmp/x &  RAPP_CENTER_E2E=http://127.0.0.1:18911 flutter test test/state/center_e2e_test.dart
// Skipped otherwise.
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/state/doc_sync.dart';
import 'package:rapp/state/inputs_sync.dart';
import 'package:rapp/state/keyed_doc.dart';
import 'package:rapp/state/pins_sync.dart';
import 'package:rapp/state/rules_sync.dart';
import 'package:rapp/state/state_link.dart';
import 'package:rapp/state/workspace_sync.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../old_workspace.dart';

void main() {
  final url = Platform.environment['RAPP_CENTER_E2E'];
  late Directory tmp;
  setUp(() => tmp = Directory.systemTemp.createTempSync('center_e2e'));
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<StateLink> link() async {
    final l = StateLink(Uri.parse(url!));
    expect(await l.health(), isTrue);
    return l;
  }

  test('routes and sizes', () async {
    final l = await link();
    expect([l.prefs, l.prefsOpen, l.inputs, l.pins, l.rules], [true, true, true, true, true]);
    expect(l.size.keys, containsAll(['prefs', 'inputs', 'pins', 'rules']));
  }, skip: url == null);

  test('workspace: two devices, same-named projects fold, Chinese names', () async {
    WorkspaceDoc dev(String n, List<Project> ps) {
      final shared = '${tmp.path}/$n/shared';
      saveWorkspace(shared, Workspace(projects: ps));
      return WorkspaceDoc(deviceDir: () => '${tmp.path}/$n/dev', sharedDir: () => shared);
    }

    final a = dev('a', [Project('pa', '远程桌面', [Member(const AppRef('1', 'x', 'X'))])]);
    final b = dev('b', [Project('pb', '远程桌面', [Member(const AppRef('2', 'y', 'Y'))]), Project('pc', '笔记')]);
    final sa = DocSync(localDir: '${tmp.path}/a/local', docs: [a]);
    final sb = DocSync(localDir: '${tmp.path}/b/local', docs: [b]);
    await sa.attach(await link());
    await sb.attach(await link());
    await sa.attach(await link());
    expect(a.workspace.projects.map((p) => p.name).toSet(), {'远程桌面', '笔记'});
    expect(b.workspace.projects.map((p) => p.name).toSet(), {'远程桌面', '笔记'});
    expect(a.workspace.projects.firstWhere((p) => p.name == '远程桌面').members.length, 2);
    expect(KeyedDoc.fromJson(a.data)!.alias.isNotEmpty || KeyedDoc.fromJson(b.data)!.alias.isNotEmpty, isTrue);
  }, skip: url == null);

  test('rules, pins, inputs end to end', () async {
    final r1 = '${tmp.path}/r1', r2 = '${tmp.path}/r2', p1 = '${tmp.path}/p1', p2 = '${tmp.path}/p2', i1 = '${tmp.path}/i1';
    for (final d in [r1, p1, i1]) {
      Directory(d).createSync(recursive: true);
    }
    File('$r1/规则.json').writeAsStringSync('{"名字":"甲"}');
    File('$p1/20261203-090000-便条.md').writeAsStringSync('记一下：明天开会');
    File('$i1/2026-12-03.jsonl').writeAsStringSync('${jsonEncode({'id': 'e2e-${DateTime.now().microsecondsSinceEpoch}', 'ts': '2026-12-03T09:00:00+09:00', 'from': {'id': '111111111'}, 'text': '你好'})}\n');
    final ra = RulesSync(dir: () => r1, localDir: '${tmp.path}/la', device: () => '111111111');
    final rb = RulesSync(dir: () => r2, localDir: '${tmp.path}/lb', device: () => '222222222');
    final pa = PinsSync(dir: () => p1, localDir: '${tmp.path}/la');
    final pb = PinsSync(dir: () => p2, localDir: '${tmp.path}/lb');
    final ia = InputsSync(ownDir: () => i1, localDir: '${tmp.path}/la', device: () => '111111111');
    final ib = InputsSync(ownDir: () => null, localDir: '${tmp.path}/lb', device: () => '222222222');
    for (final p in [ra, rb, pa, pb, ia, ib]) {
      await p.attach(await link());
    }
    expect(File('$r2/规则.json').readAsStringSync(), '{"名字":"甲"}');
    expect(File('$p2/20261203-090000-便条.md').readAsStringSync(), '记一下：明天开会');
    final cached = File('${tmp.path}/lb/inputs-cache/111111111/2026-12-03.jsonl');
    expect(cached.readAsStringSync(), contains('你好'));
    final h = await rb.history('规则');
    expect(h, isNotEmpty);
    expect(await rb.version('规则', h.first), '{"名字":"甲"}');
  }, skip: url == null);
}
