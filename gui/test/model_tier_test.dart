import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/model_tier.dart';

void main() {
  final table = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());

  test('the table has spec §2: every maker defaults to its 强 tier at H', () {
    expect(table.date, '2026-12-31');
    final want = {
      Vendor.anthropic: ['claude-fable-5-2·H', 'claude-opus-5-6·H', 'claude-sonnet-5-6·H', 'claude-haiku-5-5·M'],
      Vendor.openai: ['gpt-6.2-astra·H', 'gpt-6.2-sol·H', 'gpt-6.2-sol·M', 'gpt-6-luna·M'],
      Vendor.google: ['gemini-4-carbon·H', 'gemini-4-neon·H', 'gemini-4-hydrogen·H', 'gemini-3.5-flash-lite·M'],
      Vendor.deepseek: ['deepseek-v4-pro·MX', 'deepseek-v4-pro·H', 'deepseek-v4.1-flash·H', 'deepseek-v4.1-flash·L'],
    };
    for (final v in Vendor.values) {
      expect([for (final t in Tier.values) '${table.tiers[v]![t]!.model}·${table.tiers[v]![t]!.effort.abbr}'], want[v], reason: '$v');
      expect(table.defaults[v], Tier.strong);
      expect(table.defaultOf(v).effort, Effort.high);
    }
    // The shorts the spec lists.
    expect(table.models.map((m) => m.short).toSet(),
        {'Fa', 'Op', 'So', 'Ha', 'As', 'Sol', 'Lu', 'Carbon', 'Neon', 'Hyd', 'FL', 'V4P', 'V4F'});
  });

  test('depths: the makers\' words to the six', () {
    expect([for (final s in ['none', 'minimal', 'low', 'Medium', 'HIGH', 'xhigh', 'Extra', 'max', 'auto', '']) parseEffort(s)?.abbr],
        ['0', '0', 'L', 'M', 'H', 'XH', 'XH', 'MX', null, null]);
  });

  test('identify reads every CLI\'s way of naming a model', () {
    String? id(String s) => table.identify(s).model?.id;
    expect(id('claude-opus-5-6'), 'claude-opus-5-6');
    expect(id('claude-opus-5-6[1m]'), 'claude-opus-5-6');
    expect(id('claude-sonnet-5-6-20261101'), 'claude-sonnet-5-6');
    expect(id('opus'), 'claude-opus-5-6');
    expect(id('claude-fable-5-2'), 'claude-fable-5-2');
    expect(id('gpt-6.2-sol'), 'gpt-6.2-sol');
    expect(id('gpt-6-luna'), 'gpt-6-luna');
    expect(id('gemini-4-neon-high'), 'gemini-4-neon');
    expect(table.identify('gemini-4-neon-high').effort, Effort.high);
    expect(id('Gemini 4 Hydrogen (XHigh)'), 'gemini-4-hydrogen');
    expect(table.identify('Gemini 4 Hydrogen (XHigh)').effort, Effort.xhigh);
    final agyClaude = table.identify('Claude Sonnet 5.5 (Medium)');
    expect((agyClaude.vendor, agyClaude.model?.id, agyClaude.effort), (Vendor.anthropic, 'claude-sonnet-5-6', Effort.medium));
    expect(id('deepseek/deepseek-v4-pro'), 'deepseek-v4-pro');
    expect(table.identify('deepseek/deepseek-v4.1-flash#high').effort, Effort.high);
    expect(id('deepseek-v4.1-flash'), 'deepseek-v4.1-flash');
    // dsh-tui calls the same model deepseek-flash; OpenCode's own provider prefixes it.
    expect(id('deepseek-flash'), 'deepseek-v4.1-flash');
    expect(table.identify('deepseek-flash').vendor, Vendor.deepseek);
    expect(id('ones/deepseek-v4.1-flash'), 'deepseek-v4.1-flash');
    expect(id('deepseek-v4-pro'), 'deepseek-v4-pro');
    final terra = table.identify('gpt-5.6-terra');
    expect((terra.vendor, terra.model), (Vendor.openai, null));
    expect(table.identify('llama-3').vendor, isNull);
  });

  test('marks: model·depth, the tier from the policy, 贵 at 顶级 or MX', () {
    ModelMarkInfo m(String prog, String? model, [String? effort]) =>
        markOf(AiRun(prog: prog, model: model, effort: effort), table);
    expect(m('claude', 'claude-opus-5-6', 'high'),
        const ModelMarkInfo(vendor: Vendor.anthropic, text: 'Op·H', tier: Tier.strong, spoken: ''));
    expect(m('claude', 'claude-sonnet-5-6', 'high').tier, Tier.mid);
    // A combination the table does not list: the model's own tier.
    expect(m('claude', 'claude-opus-5-6', 'low').tier, Tier.strong);
    expect(m('claude', 'claude-fable-5-2', 'high'),
        const ModelMarkInfo(vendor: Vendor.anthropic, text: 'Fa·H', tier: Tier.top, pricey: true, spoken: ''));
    expect(m('claude', 'claude-opus-5-6', 'max').pricey, isTrue);
    expect(m('codex', 'gpt-6.2-sol', 'medium').tier, Tier.mid);
    expect(m('codex', 'gpt-6.2-sol', 'high').tier, Tier.strong);
    expect(m('opencode', 'deepseek/deepseek-v4-pro', 'max'),
        const ModelMarkInfo(vendor: Vendor.deepseek, text: 'V4P·MX', tier: Tier.top, pricey: true, spoken: ''));
    expect(m('agy', 'gemini-4-neon-high'), const ModelMarkInfo(vendor: Vendor.google, text: 'Neon·H', tier: Tier.strong, spoken: ''));
    // dsh-tui's footer: its own name for V4.1 Flash, and its pro.
    final flash = m('dsh-tui', 'deepseek-flash', 'high');
    expect((flash.vendor, flash.text, flash.tier), (Vendor.deepseek, 'V4F·H', Tier.mid));
    expect(m('dsh-tui', 'deepseek-v4-pro', 'max').text, 'V4P·MX');
    expect(m('dsh-tui', null).vendor, Vendor.deepseek);
    // No depth read: the model alone.
    expect(m('claude', 'claude-haiku-5-5').text, 'Ha');
    // Not read: ?, with the maker's icon where the CLI tells it.
    expect(m('claude', null), const ModelMarkInfo(vendor: Vendor.anthropic, text: '?', unknown: true, spoken: ''));
    expect(m('agy', null), const ModelMarkInfo(text: '?', unknown: true, spoken: ''));
    expect(markOf(const AiRun(prog: 'claude', model: 'claude-opus-5-6'), null).text, '?');
    // Read, but not in the table: its own name, in the warning look.
    expect(m('codex', 'gpt-5.6-terra', 'high'),
        const ModelMarkInfo(vendor: Vendor.openai, text: 'Terra·H', unknown: true, spoken: ''));
  });

  test('a Host policy moves a model·depth to another tier', () {
    final rows = Map.of(ModelPolicy.defaults(table).rows)..[const ModelPick(Vendor.anthropic, 'claude-opus-5-6', Effort.xhigh)] = Tier.top;
    final p = ModelPolicy(table, rows);
    final x = markOf(const AiRun(prog: 'claude', model: 'claude-opus-5-6', effort: 'xhigh'), table, policy: p);
    expect((x.tier, x.pricey), (Tier.top, true));
  });

  test('choosers: 强·H and 中·H first, MX 0 L under 更多', () {
    PickOption o(String model, Effort e, Tier t) => (pick: ModelPick(Vendor.anthropic, model, e), tier: t);
    final got = pickerOrder([
      o('claude-haiku-5-5', Effort.medium, Tier.light),
      o('claude-opus-5-6', Effort.max, Tier.strong),
      o('claude-fable-5-2', Effort.high, Tier.top),
      o('claude-sonnet-5-6', Effort.high, Tier.mid),
      o('claude-opus-5-6', Effort.low, Tier.strong),
      o('claude-opus-5-6', Effort.high, Tier.strong),
      o('claude-opus-5-6', Effort.xhigh, Tier.strong),
      o('claude-opus-5-6', Effort.none, Tier.strong),
    ]);
    expect(got.first.map((x) => x.pick.toString()).toList(), [
      'anthropic/claude-opus-5-6·H',
      'anthropic/claude-sonnet-5-6·H',
      'anthropic/claude-fable-5-2·H',
      'anthropic/claude-opus-5-6·XH',
      'anthropic/claude-haiku-5-5·M',
    ]);
    expect(got.more.map((x) => x.pick.effort.abbr).toList(), ['MX', 'L', '0']);
  });

  test('AiRun from a term row', () {
    expect(AiRun.fromJson({'prog': 'claude', 'model': 'claude-opus-5-6', 'effort': 'high'}),
        const AiRun(prog: 'claude', model: 'claude-opus-5-6', effort: 'high'));
    expect(AiRun.fromJson({'model': 'x'}), isNull);
    expect(AiRun.fromJson({'prog': 'codex', 'model': ' '}), const AiRun(prog: 'codex'));
  });

  test('a row with no ai: the AI CLI in front with the model not read; any other program, none (SF-261213-04)', () {
    for (final p in ['claude', 'codex', 'agy', 'opencode']) {
      expect(aiRunOfRow(null, p), AiRun(prog: p));
    }
    expect(aiRunOfRow(null, '/opt/homebrew/bin/codex'), const AiRun(prog: 'codex'));
    expect(aiRunOfRow(null, 'Claude.exe'), const AiRun(prog: 'claude'));
    for (final p in ['zsh', '-zsh', 'vim', 'node', 'gemini', '', null]) {
      expect(aiRunOfRow(null, p), isNull, reason: '$p');
    }
    // The row's own ai wins.
    expect(aiRunOfRow({'prog': 'claude', 'model': 'claude-opus-5-6'}, 'zsh'), const AiRun(prog: 'claude', model: 'claude-opus-5-6'));
    expect(aiRunOfRow(null, 'claude')?.model, isNull);
  });
}
