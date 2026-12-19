// AI 用量's settings page (device-tokens spec §6.3): one row per CLI the device found, with its switch, its plan, its
// monthly fee and, for Claude and agy, linking the quota; the display currency; 立即刷新 and 清除统计数据. Saving sends
// the whole settings with the revision they were read at; another device saving first sends them back to redo.
import 'dart:convert';

import 'package:flutter/material.dart';

import '../ai_usage_model.dart';
import '../components_model.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'ai_usage_source.dart';
import 'components_page.dart';
import 'controls.dart';
import 'tokens.dart';
import 'popup_motion.dart';

/// The providers whose quota needs linking (their status bar), with how the confirmation names what changes.
const aiLinkable = {'claude': 'Claude Code', 'agy': 'agy'};

/// 「设置」 from the detail: the device's AI 用量 settings page, or its 组件 page while its list has not come.
Future<void> openAiUsageSettings(BuildContext context, ComponentsSource s) async {
  final item = s.items?.where((c) => c.id == 'ai_usage').firstOrNull;
  if (item == null) return openComponentsPage(context, s);
  await Navigator.of(context).push(MaterialPageRoute<void>(builder: (ctx) => aiUsageSettingsBuilder(ctx, s, item)));
}

/// The page as the components page opens it (its 「设置 ›」).
Widget aiUsageSettingsBuilder(BuildContext context, ComponentsSource source, ComponentItem item) =>
    AiUsageSettingsPage(components: source, usage: aiUsageSourceFor(source), item: item);

/// What the confirmation before 接入 says (spec §3: nothing changes in a CLI's settings unseen), in [words]
/// (`context.uiAWords`; none: Chinese, as without the delegates).
String aiLinkText(String provider, [UiAL10n? words]) {
  final name = aiLinkable[provider] ?? aiProviderName(provider);
  return (words ?? lookupUiAL10n(currentLanguage.locale)).aiUsageSettingsLinkText(name);
}

class AiUsageSettingsPage extends StatefulWidget {
  const AiUsageSettingsPage({super.key, required this.components, required this.usage, required this.item, this.now});
  final ComponentsSource components;

  /// The device's AI usage (detected CLIs, quota links, 立即刷新…); null when it cannot be asked.
  final AiUsageSource? usage;
  final ComponentItem item;
  final DateTime Function()? now;

  @override
  State<AiUsageSettingsPage> createState() => _AiUsageSettingsPageState();
}

class _AiUsageSettingsPageState extends State<AiUsageSettingsPage> {
  late Map<String, dynamic> _draft;
  late int _rev;
  var _dirty = false;
  var _busy = false;
  String? _note;
  final _fees = <String, TextEditingController>{};

  /// Quota links as the last 接入 / 还原 answered, until a snapshot says otherwise.
  final _linked = <String, bool>{};
  AiUsage? _linkedFor;

  ComponentItem get _item => widget.components.items?.where((c) => c.id == 'ai_usage').firstOrNull ?? widget.item;
  AiUsage? get _usage => widget.usage?.usage;

  @override
  void initState() {
    super.initState();
    _reset(_item);
    widget.components.addListener(_onItem);
  }

  @override
  void dispose() {
    widget.components.removeListener(_onItem);
    for (final c in _fees.values) {
      c.dispose();
    }
    super.dispose();
  }

  /// A newer item while nothing is changed here: shown at once.
  void _onItem() {
    final i = _item;
    if (!_dirty && i.rev != _rev && mounted) setState(() => _reset(i));
  }

  void _reset(ComponentItem item) {
    final raw = item.config ?? _usage?.config ?? const {'version': 1, 'subscriptions': [], 'currency': 'USD'};
    _draft = (jsonDecode(jsonEncode(raw)) as Map).cast<String, dynamic>();
    _draft['version'] ??= 1;
    if (_draft['subscriptions'] is! List) _draft['subscriptions'] = [];
    _rev = item.rev;
    _dirty = false;
    for (final s in _subs) {
      final p = '${s['provider']}';
      final fee = s['monthly_fee'];
      final amount = fee is Map && fee['amount'] is num ? fee['amount'] as num : null;
      final text = amount == null ? '' : (amount == amount.roundToDouble() ? '${amount.round()}' : '$amount');
      (_fees[p] ??= TextEditingController()).text = text;
    }
  }

  List<Map<String, dynamic>> get _subs => [
        for (final s in _draft['subscriptions'] as List)
          if (s is Map) s.cast<String, dynamic>(),
      ];

  Map<String, dynamic> _sub(String provider) {
    final list = _draft['subscriptions'] as List;
    for (final s in list) {
      if (s is Map && s['provider'] == provider) return s.cast<String, dynamic>();
    }
    final s = <String, dynamic>{'provider': provider, 'on': false};
    list.add(s);
    return s;
  }

  /// Every CLI to list: the ones the device looked for first, then any other the settings name.
  List<String> get _providers {
    final out = <String>[for (final d in _usage?.detected ?? const <AiDetected>[]) d.provider];
    for (final s in _subs) {
      final p = '${s['provider']}';
      if (!out.contains(p)) out.add(p);
    }
    return out;
  }

  void _change(void Function() f) => setState(() {
        f();
        _dirty = true;
        _note = null;
      });

  String get _currency => switch (_draft['currency']) { final String c when aiCurrencies.containsKey(c) => c, _ => 'USD' };

  /// The settings to send, monthly fees from their fields; null (and a note) when a fee is not a number.
  Map<String, dynamic>? _config() {
    final out = (jsonDecode(jsonEncode(_draft)) as Map).cast<String, dynamic>();
    for (final s in (out['subscriptions'] as List).whereType<Map>()) {
      final text = _fees['${s['provider']}']?.text.trim() ?? '';
      if (text.isEmpty) {
        s.remove('monthly_fee');
        continue;
      }
      final amount = num.tryParse(text);
      if (amount == null || amount < 0) {
        setState(() => _note = context.uiAWords.aiUsageSettingsFeeNotNumber);
        return null;
      }
      final was = s['monthly_fee'];
      s['monthly_fee'] = {'amount': amount, 'currency': was is Map && was['currency'] is String ? was['currency'] : _currency};
      if (s['on'] == true) s['plan'] ??= 'auto';
    }
    return out;
  }

  Future<void> _save() async {
    final config = _config();
    if (config == null) return;
    setState(() {
      _busy = true;
      _note = null;
    });
    final w = context.uiAWords;
    String note;
    try {
      final r = await widget.components.set('ai_usage', config: config, rev: _rev);
      if (!mounted) return;
      _reset(r.item.config == null ? _item : r.item);
      note = r.stale ? w.aiUsageSettingsStale : w.aiUsageSettingsSaved;
    } catch (e) {
      note = componentRefusalWord(e);
    }
    if (!mounted) return;
    setState(() {
      _busy = false;
      _note = note;
    });
  }

  Future<void> _run(Future<String> Function() f) async {
    setState(() {
      _busy = true;
      _note = null;
    });
    final w = context.uiAWords;
    String note;
    try {
      note = await f();
    } catch (e) {
      note = w.aiUsageSettingsFailed('$e');
    }
    if (!mounted) return;
    setState(() {
      _busy = false;
      _note = note;
    });
  }

  Future<bool> _confirm(String title, String text, String ok, {Key? okKey}) async =>
      await showDialog<bool>(
        context: context,
        animationStyle: popupMotion(context),
        builder: (ctx) => AlertDialog(
          title: Text(title),
          content: SizedBox(width: 380, child: Text(text)),
          actions: [
            RappButton.secondary(key: const Key('ai-confirm-cancel'), label: ctx.commonWords.cancel, onPressed: () => Navigator.pop(ctx, false)),
            RappButton.primary(key: okKey ?? const Key('ai-confirm-ok'), label: ok, onPressed: () => Navigator.pop(ctx, true)),
          ],
        ),
      ) ??
      false;

  Future<void> _link(String provider, bool on) async {
    final usage = widget.usage;
    if (usage == null) return;
    final w = context.uiAWords;
    final name = aiProviderName(provider);
    if (on && !await _confirm(w.aiUsageSettingsLinkTitle(name), aiLinkText(provider, w), w.aiUsageSettingsLink)) return;
    await _run(() async {
      final linked = await usage.link(provider, on);
      _linked[provider] = linked;
      _linkedFor = _usage;
      return on
          ? (linked ? w.aiUsageSettingsLinked(name) : w.aiUsageSettingsLinkFailed)
          : (linked ? w.aiUsageSettingsRestoreFailed : w.aiUsageSettingsRestored(name));
    });
  }

  Future<void> _clear() async {
    final usage = widget.usage;
    if (usage == null) return;
    final w = context.uiAWords;
    if (!await _confirm(w.aiUsageSettingsClearStats, w.aiUsageSettingsClearText, w.aiUsageSettingsClear)) return;
    await _run(() async {
      await usage.clear();
      return w.aiUsageSettingsCleared;
    });
  }

  bool? _linkOf(String provider) {
    if (!identical(_linkedFor, _usage)) _linked.clear();
    return _linked[provider] ?? _usage?.sub(provider)?.quotaLink ?? (_sub(provider)['quota_link'] as bool?);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final listen = Listenable.merge([widget.components, ?widget.usage]);
    return ListenableBuilder(
      listenable: listen,
      builder: (context, _) {
        final offline = widget.components.offline || (widget.usage?.offline ?? false);
        final small = Theme.of(context).textTheme.bodySmall;
        final providers = _providers;
        final can = !offline && !_busy;
        return Scaffold(
          backgroundColor: t.bg,
          appBar: AppBar(
            backgroundColor: t.bg,
            foregroundColor: t.text,
            title: Text(w.aiUsageSettingsTitle(widget.components.deviceName), style: TextStyle(color: t.text)),
          ),
          body: ListView(key: const Key('ai-settings'), padding: const EdgeInsets.all(16), children: [
            if (offline)
              Padding(
                padding: const EdgeInsets.only(bottom: 8),
                child: Text(componentsOfflineText, key: const Key('ai-settings-offline'), style: TextStyle(color: t.muted)),
              ),
            if (providers.isEmpty) Text(w.aiUsageSettingsNoTools, style: TextStyle(color: t.muted)),
            for (final (i, p) in providers.indexed) ...[
              if (i > 0) Divider(color: t.line, height: t.stroke),
              _row(context, t, small, p, enabled: can),
            ],
            const SizedBox(height: 12),
            Row(children: [
              Text(w.aiUsageSettingsCurrency, style: TextStyle(color: t.text)),
              const SizedBox(width: 12),
              RappDropdown<String>(
                key: const Key('ai-currency'),
                label: Text(aiCurrencies[_currency]!),
                current: _currency,
                enabled: can,
                items: [for (final e in aiCurrencies.entries) RappMenuItem(value: e.key, label: e.value, key: Key('ai-currency-${e.key}'))],
                onSelected: (c) => _change(() => _draft['currency'] = c),
              ),
            ]),
            const SizedBox(height: 12),
            Wrap(spacing: 8, runSpacing: 8, children: [
              RappButton.primary(key: const Key('ai-save'), label: w.aiUsageSettingsSave, onPressed: can && _dirty ? _save : null),
              RappButton.secondary(
                key: const Key('ai-refresh-now'),
                label: w.aiUsageSettingsRefreshNow,
                onPressed: can && widget.usage != null
                    ? () => _run(() async {
                          await widget.usage!.refresh();
                          return w.aiUsageSettingsRefreshed;
                        })
                    : null,
              ),
              RappButton.secondary(
                  key: const Key('ai-clear'), label: w.aiUsageSettingsClearStats, onPressed: can && widget.usage != null ? _clear : null),
            ]),
            if (_note != null)
              Padding(
                padding: const EdgeInsets.only(top: 8),
                child: Text(_note!, key: const Key('ai-settings-note'), style: small?.copyWith(color: t.accent)),
              ),
          ]),
        );
      },
    );
  }

  Widget _row(BuildContext context, RappTokens t, TextStyle? small, String p, {required bool enabled}) {
    final d = _usage?.detected.where((x) => x.provider == p).firstOrNull;
    final supported = d?.supported ?? aiPlans.containsKey(p);
    final caps = d?.caps ?? const <String>[];
    final entry = _sub(p);
    final on = entry['on'] == true && supported;
    final name = d != null && d.name.isNotEmpty ? d.name : aiProviderName(p);
    final now = (widget.now ?? DateTime.now)();
    final w = context.uiAWords;
    final status = d == null
        ? (supported ? '' : w.aiUsageSettingsUnsupported)
        : !d.found
            ? w.aiUsageSettingsNotFound
            : !supported
                ? w.aiUsageSettingsFoundUnsupported
                : d.lastUsed != null
                    ? w.aiUsageSettingsFoundUsed(aiAgoWord(d.lastUsed!, now))
                    : w.aiUsageSettingsFound;
    final plan = '${entry['plan'] ?? 'auto'}';
    final auto = _usage?.sub(p);
    final autoName = auto == null || auto.planSource != 'auto' ? w.aiUsageSettingsUnknown : aiPlanName(auto.plan);
    String planLabel(String v) => v == 'auto' ? w.aiUsageSettingsAuto(autoName) : aiPlanName(v);
    final plans = ['auto', ...?aiPlans[p], 'api', 'none'];
    final linked = _linkOf(p);
    final muted = small?.copyWith(color: t.muted);
    Widget field(String label, Widget child) => Padding(
          padding: const EdgeInsets.only(top: 4),
          child: Row(children: [SizedBox(width: 40, child: Text(label, style: muted)), Flexible(child: child)]),
        );
    return Padding(
      key: Key('ai-provider-$p'),
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          Checkbox(
            key: Key('ai-on-$p'),
            value: on,
            onChanged: enabled && supported ? (v) => _change(() => entry['on'] = v == true) : null,
          ),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(name, style: TextStyle(color: supported ? t.text : t.muted, fontWeight: FontWeight.w600)),
              Text(status, key: Key('ai-status-$p'), style: muted),
            ]),
          ),
        ]),
        if (on)
          Padding(
            padding: const EdgeInsets.only(left: 48),
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              field(
                w.aiUsageSettingsPlan,
                Align(
                  alignment: Alignment.centerLeft,
                  child: RappDropdown<String>(
                    key: Key('ai-plan-$p'),
                    label: Text(planLabel(plans.contains(plan) ? plan : 'auto')),
                    current: plans.contains(plan) ? plan : 'auto',
                    enabled: enabled,
                    items: [for (final v in plans) RappMenuItem(value: v, label: planLabel(v), key: Key('ai-plan-$p-$v'))],
                    onSelected: (v) => _change(() => entry['plan'] = v),
                  ),
                ),
              ),
              if (plan != 'api' && plan != 'none')
                field(
                  w.aiUsageSettingsFee,
                  Row(children: [
                    SizedBox(
                      width: 120,
                      child: TextField(
                        key: Key('ai-fee-$p'),
                        controller: _fees[p] ??= TextEditingController(),
                        enabled: enabled,
                        keyboardType: const TextInputType.numberWithOptions(decimal: true),
                        style: TextStyle(color: t.text),
                        decoration: InputDecoration(
                          isDense: true,
                          prefixText: aiCurrencySymbol(switch (entry['monthly_fee']) {
                            {'currency': final String c} => c,
                            _ => _currency,
                          }),
                        ),
                        onChanged: (_) => _change(() {}),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Text(w.aiUsageSettingsOptional, style: muted),
                  ]),
                ),
              if (aiLinkable.containsKey(p))
                field(
                  w.aiUsageSettingsQuota,
                  Wrap(spacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
                    Text(linked == true ? w.aiUsageSettingsLinkedState : w.aiUsageSettingsUnlinkedState, key: Key('ai-link-state-$p'), style: small?.copyWith(color: t.text)),
                    if (linked == true)
                      RappButton.quiet(
                          key: Key('ai-unlink-$p'), label: w.aiUsageSettingsRestore, onPressed: enabled && widget.usage != null ? () => _link(p, false) : null)
                    else
                      RappButton.secondary(
                          key: Key('ai-link-$p'), label: w.aiUsageSettingsLink, onPressed: enabled && widget.usage != null ? () => _link(p, true) : null),
                  ]),
                )
              else if (caps.contains('quota'))
                field(w.aiUsageSettingsQuota, Text(w.aiUsageSettingsAutoRead, style: small?.copyWith(color: t.text))),
              if (d != null && !caps.contains('usage'))
                Padding(
                  padding: const EdgeInsets.only(top: 4),
                  child: Text(w.aiUsageSettingsNoTokens, key: Key('ai-no-tokens-$p'), style: muted),
                ),
            ]),
          ),
      ]),
    );
  }
}
