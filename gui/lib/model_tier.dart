// Which maker, which model and how deep it thinks, for a card's mark and the Host's model policy (model-tier spec,
// docs/superpowers/specs/2026-12-12-rapp-model-tier-marks-design.md). The table itself is data:
// assets/model_tiers.json, read once at start ([ModelTable.current]); rapp-term reads the same file.
import 'dart:convert';

import 'l10n/root/root_now.dart';

/// The makers the table knows, in its order.
enum Vendor { anthropic, openai, google, deepseek }

Vendor? vendorOf(String id) => Vendor.values.where((v) => v.name == id).firstOrNull;

/// The four tiers, strongest first: 顶级, 强, 中, 轻.
enum Tier { top, strong, mid, light }

Tier? tierOf(String id) => Tier.values.where((t) => t.name == id).firstOrNull;

/// The tier's name on screen. MODELS.md's own names (顶级 强 中 轻) are the Host's, not these: rApp writes the ids.
String tierWord(Tier t) => switch (t) {
      Tier.top => rootNow.modelTierTop,
      Tier.strong => rootNow.modelTierStrong,
      Tier.mid => rootNow.modelTierMid,
      Tier.light => rootNow.modelTierLight,
    };

/// The six depths of thinking, least first, with the short form a card writes.
enum Effort {
  none('0'),
  low('L'),
  medium('M'),
  high('H'),
  xhigh('XH'),
  max('MX');

  const Effort(this.abbr);
  final String abbr;

  /// The depth in words, in the language the app shows now.
  String get word => switch (this) {
        Effort.none => rootNow.modelTierEffortNone,
        Effort.low => rootNow.modelTierEffortLow,
        Effort.medium => rootNow.modelTierEffortMedium,
        Effort.high => rootNow.modelTierEffortHigh,
        Effort.xhigh => rootNow.modelTierEffortXhigh,
        Effort.max => rootNow.modelTierEffortMax,
      };
}

Effort? effortOfAbbr(String abbr) => Effort.values.where((e) => e.abbr == abbr).firstOrNull;

/// What a CLI or a config calls a depth: low, medium, high, xhigh (Google's Extra), max; none, minimal and off are 0.
Effort? parseEffort(String? raw) {
  final s = raw?.trim().toLowerCase();
  if (s == null || s.isEmpty) return null;
  return switch (s) {
    'none' || 'minimal' || 'off' || '0' => Effort.none,
    'low' || 'l' => Effort.low,
    'medium' || 'med' || 'm' => Effort.medium,
    'high' || 'h' => Effort.high,
    'xhigh' || 'extra' || 'extra-high' || 'x-high' || 'xh' => Effort.xhigh,
    'max' || 'mx' => Effort.max,
    _ => null,
  };
}

/// One model of the table.
class TableModel {
  const TableModel({required this.vendor, required this.id, required this.name, required this.short, required this.tier, required this.match});
  final Vendor vendor;
  final String id, name, short;

  /// The tier the model itself is in: where a model·depth the policy does not list goes.
  final Tier tier;
  final RegExp match;
}

/// A model at a depth: one line of a tier, or of a policy.
class ModelPick {
  const ModelPick(this.vendor, this.model, this.effort);
  final Vendor vendor;
  final String model;
  final Effort effort;

  @override
  bool operator ==(Object other) => other is ModelPick && other.vendor == vendor && other.model == model && other.effort == effort;

  @override
  int get hashCode => Object.hash(vendor, model, effort);

  @override
  String toString() => '${vendor.name}/$model·${effort.abbr}';
}

/// What a raw model name says: the maker (null: not known), the table's model (null: not in the table), and the depth
/// the name itself carries (agy's \`gemini-4-neon-high\`, 「Claude Sonnet 5.5 (Medium)」).
class Identified {
  const Identified({this.vendor, this.model, this.effort, required this.raw, required this.plain});
  final Vendor? vendor;
  final TableModel? model;
  final Effort? effort;
  final String raw;

  /// [raw] as it is matched: lower case, dashes, no maker prefix, date, context tag or depth.
  final String plain;
}

class ModelTable {
  ModelTable._(this.date, this.models, this.tiers, this.defaults, this._detect, this.vendorNames, this.efforts);

  /// When the table was last checked against the makers' pages.
  final String date;
  final List<TableModel> models;

  /// Each maker's four tiers.
  final Map<Vendor, Map<Tier, ModelPick>> tiers;

  /// Each maker's default tier (强).
  final Map<Vendor, Tier> defaults;
  final Map<Vendor, RegExp> _detect;
  final Map<Vendor, String> vendorNames;

  /// The depths each maker has (spec §1), least first; all six where the table does not say.
  final Map<Vendor, List<Effort>> efforts;

  /// The table this run uses; null until it is read (a card then writes ?).
  static ModelTable? current;

  static ModelTable parse(String text) {
    final j = jsonDecode(text) as Map<String, dynamic>;
    final models = <TableModel>[];
    final tiers = <Vendor, Map<Tier, ModelPick>>{};
    final defaults = <Vendor, Tier>{};
    final detect = <Vendor, RegExp>{};
    final names = <Vendor, String>{};
    final efforts = <Vendor, List<Effort>>{};
    for (final v in (j['vendors'] as List).cast<Map<String, dynamic>>()) {
      final vendor = vendorOf(v['id'] as String);
      if (vendor == null) continue;
      names[vendor] = v['name'] as String;
      detect[vendor] = RegExp(v['detect'] as String);
      for (final m in (v['models'] as List).cast<Map<String, dynamic>>()) {
        models.add(TableModel(
          vendor: vendor,
          id: m['id'] as String,
          name: m['name'] as String,
          short: m['short'] as String,
          tier: tierOf(m['tier'] as String)!,
          match: RegExp(m['match'] as String),
        ));
      }
      final t = <Tier, ModelPick>{};
      (v['tiers'] as Map<String, dynamic>).forEach((k, x) {
        final pair = (x as List).cast<String>();
        t[tierOf(k)!] = ModelPick(vendor, pair[0], effortOfAbbr(pair[1])!);
      });
      tiers[vendor] = t;
      defaults[vendor] = tierOf(v['default'] as String) ?? Tier.strong;
      final e = [for (final x in (v['efforts'] as List?) ?? const []) ?effortOfAbbr('$x')];
      efforts[vendor] = e.isEmpty ? Effort.values : (e..sort((a, b) => a.index.compareTo(b.index)));
    }
    return ModelTable._(j['date'] as String, models, tiers, defaults, detect, names, efforts);
  }

  TableModel? model(String id) => models.where((m) => m.id == id).firstOrNull;

  /// The table's model [raw] names: by its id, else as [identify] reads it.
  TableModel? modelOf(String raw) => model(raw.trim().toLowerCase()) ?? identify(raw).model;

  /// Each maker's default: its 强 tier's model·depth.
  ModelPick defaultOf(Vendor v) => tiers[v]![defaults[v]!]!;

  static final _bracketTail = RegExp(r'\[[^\]]*\]$');
  static final _parenEffort = RegExp(r'\(([^)]*)\)\s*$');
  static final _dateTail = RegExp(r'-\d{8}$');
  static final _effortTail = RegExp(r'-(none|minimal|low|medium|high|xhigh|max)$');

  Identified identify(String raw) {
    var s = raw.trim().toLowerCase().replaceFirst(_bracketTail, '').trim();
    Effort? effort;
    final paren = _parenEffort.firstMatch(s);
    if (paren != null) {
      effort = parseEffort(paren[1]);
      s = s.substring(0, paren.start).trim();
    }
    final hash = s.indexOf('#');
    if (hash >= 0) {
      effort ??= parseEffort(s.substring(hash + 1));
      s = s.substring(0, hash);
    }
    if (s.contains('/')) s = s.substring(s.lastIndexOf('/') + 1);
    s = s.replaceAll(RegExp(r'[\s._]+'), '-').replaceFirst(_dateTail, '');
    final tail = _effortTail.firstMatch(s);
    if (tail != null) {
      effort ??= parseEffort(tail[1]);
      s = s.substring(0, tail.start);
    }
    final m = models.where((m) => m.match.hasMatch(s)).firstOrNull;
    final vendor = m?.vendor ?? _detect.entries.where((e) => e.value.hasMatch(s)).firstOrNull?.key;
    return Identified(vendor: vendor, model: m, effort: effort, raw: raw, plain: s);
  }
}

/// The maker a CLI's own models come from, where it has one maker (claude, codex); null for agy and opencode, which run
/// more than one maker's.
Vendor? vendorOfProg(String? prog) =>
    switch (prog) { 'claude' => Vendor.anthropic, 'codex' => Vendor.openai, 'dsh-tui' => Vendor.deepseek, _ => null };

/// What runs in a terminal, as the device reports it (\`ai\` of a term row): the AI CLI, and the model and depth it
/// is on as read there (null: not read).
class AiRun {
  const AiRun({required this.prog, this.model, this.effort});
  final String prog;
  final String? model, effort;

  static AiRun? fromJson(Object? v) {
    if (v is! Map) return null;
    final prog = v['prog'];
    if (prog is! String || prog.isEmpty) return null;
    String? s(Object? x) => x is String && x.trim().isNotEmpty ? x.trim() : null;
    return AiRun(prog: prog, model: s(v['model']), effort: s(v['effort']));
  }

  @override
  bool operator ==(Object other) => other is AiRun && other.prog == prog && other.model == model && other.effort == effort;

  @override
  int get hashCode => Object.hash(prog, model, effort);

  @override
  String toString() => 'AiRun($prog, $model, $effort)';
}

/// The AI CLIs whose model a card marks (model-tier spec §4).
const aiClis = {'claude', 'codex', 'agy', 'opencode', 'dsh-tui'};

/// What runs in a terminal from its row: the row's `ai`; else, when the program in front ([fg], the row's `fg`) is one
/// of [aiClis], that CLI with the model not read, so its card writes ? (SF-261213-04): a terminal whose process
/// started before its device read models (0.15.210), or a device that reads none. Null for any other program.
AiRun? aiRunOfRow(Object? ai, Object? fg) {
  final run = AiRun.fromJson(ai);
  if (run != null || fg is! String) return run;
  var prog = fg.trim().split(RegExp(r'[/\\]')).last.toLowerCase();
  if (prog.startsWith('-')) prog = prog.substring(1);
  if (prog.endsWith('.exe')) prog = prog.substring(0, prog.length - 4);
  return aiClis.contains(prog) ? AiRun(prog: prog) : null;
}

/// Which tier each model·depth is in for one Host (its 模型策略), over the table: a model·depth it does not list is in
/// the model's own tier.
class ModelPolicy {
  ModelPolicy(this.table, Map<ModelPick, Tier> rows) : rows = Map.unmodifiable(rows);

  /// The table's own tiers: each maker's four model·depths.
  factory ModelPolicy.defaults(ModelTable table) => ModelPolicy(table, {
        for (final e in table.tiers.entries)
          for (final t in e.value.entries) t.value: t.key,
      });

  final ModelTable table;
  final Map<ModelPick, Tier> rows;

  Tier? tierOf(TableModel model, Effort? effort) {
    if (effort != null) {
      final r = rows[ModelPick(model.vendor, model.id, effort)];
      if (r != null) return r;
    }
    return model.tier;
  }
}

/// The policy of a Host's confirmed rows (its component's `detail.models`: `[{vendor, model, effort, tier}]`) over
/// [table]; null when it has none the table knows. A row whose maker, model, depth or tier is not known is left out.
ModelPolicy? policyOfRows(ModelTable table, Object? rows) {
  if (rows is! List) return null;
  final out = <ModelPick, Tier>{};
  for (final r in rows) {
    if (r is! Map) continue;
    final vendor = vendorOf('${r['vendor']}');
    final model = r['model'] is String ? table.modelOf(r['model'] as String) : null;
    final effort = effortOfAbbr('${r['effort']}') ?? parseEffort('${r['effort']}');
    final tier = tierOf('${r['tier']}');
    if (vendor == null || model == null || model.vendor != vendor || effort == null || tier == null) continue;
    out[ModelPick(vendor, model.id, effort)] = tier;
  }
  return out.isEmpty ? null : ModelPolicy(table, out);
}

/// What a card's mark shows (spec §4): [vendor]'s icon (none: not known), [text] (\`Op·H\`, \`?\`), the tier's look
/// ([tier]; null with [unknown] for the warning look), and 贵.
class ModelMarkInfo {
  const ModelMarkInfo({this.vendor, required this.text, this.tier, this.pricey = false, this.unknown = false, required this.spoken});
  final Vendor? vendor;
  final String text;
  final Tier? tier;
  final bool pricey;

  /// Not read, or a model the table does not have: the faint warning frame.
  final bool unknown;

  /// What a screen reader and the long-press detail say.
  final String spoken;

  @override
  bool operator ==(Object other) =>
      other is ModelMarkInfo &&
      other.vendor == vendor &&
      other.text == text &&
      other.tier == tier &&
      other.pricey == pricey &&
      other.unknown == unknown;

  @override
  int get hashCode => Object.hash(vendor, text, tier, pricey, unknown);

  @override
  String toString() => 'ModelMarkInfo($vendor, $text, $tier, pricey: $pricey, unknown: $unknown)';
}

/// The mark of [run]: \`?\` when the model is not read (with the maker's icon where the CLI tells it); the model's short
/// form and the depth, in the tier [policy] puts them; a model the table does not have, its own last word in the
/// warning look. Null [table]: nothing is known yet, \`?\`.
ModelMarkInfo markOf(AiRun run, ModelTable? table, {ModelPolicy? policy}) {
  final progVendor = vendorOfProg(run.prog);
  final raw = run.model;
  if (table == null || raw == null) {
    return ModelMarkInfo(vendor: progVendor, text: '?', unknown: true, spoken: rootNow.modelTierUnread);
  }
  final id = table.identify(raw);
  final effort = parseEffort(run.effort) ?? id.effort;
  final vendor = id.vendor ?? progVendor;
  final depth = effort == null ? '' : '·${effort.abbr}';
  final m = id.model;
  if (m == null) {
    final words = id.plain.split('-').where((w) => w.isNotEmpty && !RegExp(r'^\d+$').hasMatch(w)).toList();
    final last = words.isEmpty ? '?' : words.last;
    var short = last.length > 6 ? last.substring(0, 6) : last;
    if (short != '?') short = '${short[0].toUpperCase()}${short.substring(1)}';
    return ModelMarkInfo(
        vendor: vendor, text: '$short$depth', unknown: true, pricey: effort == Effort.max, spoken: rootNow.modelTierNotInTable(raw));
  }
  final tier = (policy ?? ModelPolicy.defaults(table)).tierOf(m, effort);
  final pricey = tier == Tier.top || effort == Effort.max;
  final spoken = [
    '${m.name}${effort == null ? '' : ' · ${effort.abbr}'}',
    if (tier != null) rootNow.modelTierSpokenTier(tierWord(tier)),
    if (pricey) rootNow.modelTierPricey,
  ].join(rootNow.modelTierSpokenSep);
  return ModelMarkInfo(vendor: m.vendor, text: '${m.short}$depth', tier: tier, pricey: pricey, spoken: spoken);
}

/// A model·depth to choose, and its tier.
typedef PickOption = ({ModelPick pick, Tier tier});

/// Where the model choosers put [options] (spec §5): 强·H and 中·H first, then the others as usual; MX, 0 and L go
/// under 「更多」.
({List<PickOption> first, List<PickOption> more}) pickerOrder(List<PickOption> options) =>
    pickerOrderBy(options, tier: (o) => o.tier, effort: (o) => o.pick.effort);

/// [pickerOrder] of any option that has a [tier] and an [effort].
({List<T> first, List<T> more}) pickerOrderBy<T>(List<T> options, {required Tier Function(T) tier, required Effort Function(T) effort}) {
  int rank(T o) => switch ((tier(o), effort(o))) {
        (Tier.strong, Effort.high) => 0,
        (Tier.mid, Effort.high) => 1,
        _ => 2,
      };
  bool rare(T o) => effort(o) == Effort.max || effort(o) == Effort.none || effort(o) == Effort.low;
  int byTier(T a, T b) {
    final r = rank(a).compareTo(rank(b));
    if (r != 0) return r;
    final t = tier(a).index.compareTo(tier(b).index);
    if (t != 0) return t;
    return effort(b).index.compareTo(effort(a).index);
  }

  final first = options.where((o) => !rare(o)).toList()..sort(byTier);
  final more = options.where(rare).toList()..sort(byTier);
  return (first: first, more: more);
}
