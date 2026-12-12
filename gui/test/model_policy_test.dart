import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import 'fakes.dart';

void main() {
  final table = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());

  test('the depths each maker has (spec §1)', () {
    String abbrs(Vendor v) => table.efforts[v]!.map((e) => e.abbr).join(' ');
    expect(abbrs(Vendor.anthropic), '0 L M H XH MX');
    expect(abbrs(Vendor.openai), '0 L M H XH MX');
    expect(abbrs(Vendor.google), 'L M H XH');
    expect(abbrs(Vendor.deepseek), '0 L H MX');
  });

  group('a Host\'s confirmed rows as a policy', () {
    test('rows the table knows; the rest left out', () {
      final p = policyOfRows(table, [
        {'vendor': 'anthropic', 'model': 'claude-sonnet-5-5', 'effort': 'H', 'tier': 'strong'},
        {'vendor': 'openai', 'model': 'gpt-6.2-sol', 'effort': 'M', 'tier': 'light'},
        {'vendor': 'qwen', 'model': 'qwen3-max', 'effort': 'H', 'tier': 'mid'},
        {'vendor': 'anthropic', 'model': 'claude-unknown-9', 'effort': 'H', 'tier': 'mid'},
        {'vendor': 'openai', 'model': 'claude-opus-5-5', 'effort': 'H', 'tier': 'top'},
        {'vendor': 'anthropic', 'model': 'claude-opus-5-5', 'effort': 'H', 'tier': 'huge'},
        'not a row',
      ])!;
      expect(p.rows, {
        const ModelPick(Vendor.anthropic, 'claude-sonnet-5-5', Effort.high): Tier.strong,
        const ModelPick(Vendor.openai, 'gpt-6.2-sol', Effort.medium): Tier.light,
      });
      // The card's tier follows it; a model·depth it does not list is in the model's own tier.
      expect(markOf(const AiRun(prog: 'claude', model: 'claude-sonnet-5-5', effort: 'high'), table, policy: p).tier, Tier.strong);
      expect(markOf(const AiRun(prog: 'claude', model: 'claude-opus-5-5', effort: 'high'), table, policy: p).tier, Tier.strong);
      expect(markOf(const AiRun(prog: 'claude', model: 'claude-haiku-5-5', effort: 'high'), table, policy: p).tier, Tier.light);
    });

    test('none it can read: null (the table\'s own)', () {
      expect(policyOfRows(table, null), isNull);
      expect(policyOfRows(table, []), isNull);
      expect(policyOfRows(table, [{'vendor': 'qwen', 'model': 'q', 'effort': 'H', 'tier': 'mid'}]), isNull);
    });
  });

  group('MainState.modelPolicyOf', () {
    late FakeTransport t;
    late HubClient hub;
    late Directory tmp;
    late MainState st;
    final saved = ModelTable.current;

    void host(Object? models) {
      hub.components['111'] = [
        {
          'id': 'host',
          'name': 'Host',
          'on': true,
          'supported': true,
          'status': 'running',
          if (models != null) 'detail': {'models': models},
        },
      ];
    }

    setUp(() async {
      final c = caps;
      addTearDown(() => caps = c);
      caps = PlatformCaps.forOs('ios');
      ModelTable.current = table;
      addTearDown(() => ModelTable.current = saved);
      tmp = Directory.systemTemp.createTempSync('model_policy');
      addTearDown(() => tmp.deleteSync(recursive: true));
      t = FakeTransport();
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
      addTearDown(st.dispose);
    });

    test('from the Host component\'s detail.models; null without; kept while the list is the same', () {
      expect(st.modelPolicyOf('111'), isNull);
      host(null);
      expect(st.modelPolicyOf('111'), isNull);
      host([
        {'vendor': 'anthropic', 'model': 'claude-sonnet-5-5', 'effort': 'H', 'tier': 'strong'},
      ]);
      final p = st.modelPolicyOf('111')!;
      expect(p.rows.values.single, Tier.strong);
      expect(identical(st.modelPolicyOf('111'), p), isTrue);
      // A new list: made again.
      host([
        {'vendor': 'anthropic', 'model': 'claude-sonnet-5-5', 'effort': 'H', 'tier': 'top'},
      ]);
      expect(st.modelPolicyOf('111')!.rows.values.single, Tier.top);
      expect(st.modelPolicyOf('222'), isNull);
    });

    test('no table yet: null', () {
      ModelTable.current = null;
      host([
        {'vendor': 'anthropic', 'model': 'claude-sonnet-5-5', 'effort': 'H', 'tier': 'strong'},
      ]);
      expect(st.modelPolicyOf('111'), isNull);
    });
  });

  group('the 模型 page\'s pieces', () {
    test('host_get\'s models read leniently', () {
      final m = HostModels.from({
        'file': 'MODELS.md',
        'rev': 'm1',
        'rows': [
          {'vendor': 'anthropic', 'model': 'claude-opus-5-5', 'effort': 'H', 'tier': 'strong'},
          {'vendor': 'anthropic'},
        ],
        'uses': '- 写代码：强',
        'confirmed': false,
        'draft': true,
        'errors': [
          {'line': 7, 'text': '| x | y |', 'why': '要有 4 格'},
        ],
      });
      expect((m.rev, m.rows.length, m.uses, m.confirmed, m.draft, m.problem), ('m1', 1, '- 写代码：强', false, true, null));
      expect((m.errors.single.line, m.errors.single.text), (7, '| x | y |'));
      expect(m.canConfirm, isFalse);
      expect(HostModels.from({'error': 'MODELS.md 读不了'}).problem, 'MODELS.md 读不了');
    });

    test('the body host_set gets: models alone, at its rev', () {
      final m = HostModels.from({'rev': 'm1', 'rows': [], 'confirmed': false});
      expect(hostModelsBody(m, confirm: true), {
        'models': {'rev': 'm1', 'confirm': true},
      });
      const row = HostModelRow('anthropic', 'claude-opus-5-5', 'H', 'strong');
      expect(hostModelsBody(m, rows: [row], uses: 'u', confirm: true), {
        'models': {
          'rev': 'm1',
          'rows': [
            {'vendor': 'anthropic', 'model': 'claude-opus-5-5', 'effort': 'H', 'tier': 'strong'},
          ],
          'uses': 'u',
          'confirm': true,
        },
      });
    });

    test('加一个: each maker\'s model·depths not in the list, 强·H and 中·H first, MX 0 L under 更多', () {
      final have = [const HostModelRow('anthropic', 'claude-haiku-5-5', 'M', 'light')];
      final groups = hostModelChoices(table, have);
      expect(groups.map((g) => g.vendor), Vendor.values);
      final a = groups.first;
      String s(PickOption o) => '${o.pick.model}·${o.pick.effort.abbr}=${o.tier.name}';
      expect(a.first.take(2).map(s), ['claude-opus-5-5·H=strong', 'claude-sonnet-5-5·H=mid']);
      expect(a.first.map(s), isNot(contains('claude-haiku-5-5·M=light')));
      expect(a.first.every((o) => const {Effort.medium, Effort.high, Effort.xhigh}.contains(o.pick.effort)), isTrue);
      expect(a.more.every((o) => const {Effort.max, Effort.none, Effort.low}.contains(o.pick.effort)), isTrue);
      expect(a.more.map(s), contains('claude-fable-5-2·MX=top'));
      // Google has no 0.
      expect(groups[2].more.any((o) => o.pick.effort == Effort.none), isFalse);
    });
  });
}
