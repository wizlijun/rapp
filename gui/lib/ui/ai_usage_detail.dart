// AI 用量's detail (device-tokens spec §11.2): three tabs, 概览 · 任务 · 每天, with 刷新 and 设置 at the top right. On a
// computer it floats over the overview as a dialog; on a phone it is a page of its own.
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../ai_usage_model.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'ai_usage_source.dart';
import 'controls.dart';
import 'tab_chip.dart';
import 'tokens.dart';
import 'popup_motion.dart';

/// The colour of a quota level, the same as the 余力 row's: 正常 secondary, 注意 orange, 危险 red.
Color aiColour(RappTokens t, AiLevel l) => switch (l) {
      AiLevel.ok => t.muted,
      AiLevel.warn => t.warn,
      AiLevel.danger => t.danger,
    };

/// A failure as the detail says it, in [words] (`context.uiAWords`; none: Chinese, as without the delegates). The
/// texts looked for are the service's English errors.
String aiErrorWord(Object e, [UiAL10n? words]) {
  final w = words ?? lookupUiAL10n(currentLanguage.locale);
  final s = '$e';
  if (s.contains('not supported')) return w.aiUsageDetailErrorKey;
  if (s.contains('component_off')) return w.aiUsageDetailErrorOff;
  if (s.contains('no data')) return w.aiUsageDetailErrorNoData;
  if (s.contains('unknown')) return w.aiUsageDetailErrorOld;
  return w.aiUsageDetailErrorOther(s);
}

/// Opens the detail of [source]: a dialog, or with [fullScreen] a page (phone). [onSettings] is 「设置」.
Future<void> showAiUsageDetail(BuildContext context, AiUsageSource source,
    {VoidCallback? onSettings, void Function(AiTask task)? onTerm, bool fullScreen = false, DateTime Function()? now}) {
  if (fullScreen) {
    return Navigator.of(context).push(MaterialPageRoute<void>(builder: (ctx) {
      final t = RappTokens.of(ctx);
      return Scaffold(
        backgroundColor: t.bg,
        body: SafeArea(
            child: AiUsageDetail(
                source: source, onSettings: onSettings, onTerm: onTerm, now: now, onClose: () => Navigator.pop(ctx))),
      );
    }));
  }
  return showDialog<void>(
    context: context,
    animationStyle: popupMotion(context),
    builder: (ctx) {
      final t = RappTokens.of(ctx);
      final size = MediaQuery.sizeOf(ctx);
      return Dialog(
        backgroundColor: t.bg,
        insetPadding: const EdgeInsets.all(16),
        child: ConstrainedBox(
          constraints: BoxConstraints(maxWidth: 640, maxHeight: math.max(320, size.height * .85)),
          child: AiUsageDetail(
              source: source, onSettings: onSettings, onTerm: onTerm, now: now, onClose: () => Navigator.pop(ctx)),
        ),
      );
    },
  );
}

enum AiTab { overview, tasks, daily }

class AiUsageDetail extends StatefulWidget {
  const AiUsageDetail(
      {super.key, required this.source, this.onSettings, this.onTerm, this.onClose, this.now, this.tab = AiTab.overview});
  final AiUsageSource source;
  final VoidCallback? onSettings;

  /// Goes to the rapp terminal a task runs in (the detail closes first); null where it cannot.
  final void Function(AiTask task)? onTerm;
  final VoidCallback? onClose;
  final DateTime Function()? now;
  final AiTab tab;

  @override
  State<AiUsageDetail> createState() => _AiUsageDetailState();
}

class _AiUsageDetailState extends State<AiUsageDetail> {
  late AiTab _tab = widget.tab;

  /// Builds again now and then, so 「最后刷新」 and the greying follow the clock while no new snapshot comes.
  late final Timer _clock;

  @override
  void initState() {
    super.initState();
    _clock = Timer.periodic(const Duration(seconds: 30), (_) {
      if (mounted) setState(() {});
    });
  }

  @override
  void dispose() {
    _clock.cancel();
    super.dispose();
  }
  var _refreshing = false;
  String? _note;

  /// Bumped by 刷新, so the open tab asks again.
  var _round = 0;

  DateTime _now() => (widget.now ?? DateTime.now)();

  Future<void> _refresh() async {
    setState(() {
      _refreshing = true;
      _note = null;
    });
    final w = context.uiAWords;
    String? note;
    try {
      await widget.source.refresh();
    } catch (e) {
      note = aiErrorWord(e, w);
    }
    if (!mounted) return;
    setState(() {
      _refreshing = false;
      _note = note;
      _round++;
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final s = widget.source;
    return ListenableBuilder(
      listenable: s,
      builder: (context, _) {
        final u = s.usage;
        final small = Theme.of(context).textTheme.bodySmall;
        return Column(key: const Key('ai-detail'), crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 8, 0),
            child: Row(children: [
              Expanded(
                child: Text(w.aiUsageDetailTitle(s.deviceName),
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
              ),
              RappButton.quiet(
                key: const Key('ai-refresh'),
                label: _refreshing ? w.aiUsageDetailRefreshing : w.aiUsageDetailRefresh,
                onPressed: _refreshing || s.offline || u == null ? null : _refresh,
              ),
              if (widget.onSettings != null)
                RappButton.quiet(key: const Key('ai-settings'), label: context.commonWords.settings, onPressed: widget.onSettings),
              if (widget.onClose != null)
                IconButton(
                  key: const Key('ai-close'),
                  tooltip: context.commonWords.close,
                  onPressed: widget.onClose,
                  icon: Icon(Icons.close, size: 18, color: t.muted),
                ),
            ]),
          ),
          // One row of tabs sharing the width, as the session list's grouping (design language §8).
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 4, 16, 4),
            child: Row(children: [
              for (final (i, (tab, label)) in [(AiTab.overview, w.aiUsageDetailTabOverview), (AiTab.tasks, w.aiUsageDetailTabTasks), (AiTab.daily, w.aiUsageDetailTabDaily)].indexed) ...[
                if (i > 0) const SizedBox(width: 6),
                Expanded(
                  child: TabChip(
                    key: Key('ai-tab-${tab.name}'),
                    label: label,
                    selected: _tab == tab,
                    onTap: () => setState(() => _tab = tab),
                  ),
                ),
              ],
            ]),
          ),
          if (_note != null)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 16),
              child: Text(_note!, key: const Key('ai-detail-note'), style: small?.copyWith(color: t.accent)),
            ),
          Flexible(
            child: u == null
                ? Padding(
                    padding: const EdgeInsets.all(16),
                    child: Text(w.aiUsageDetailEmpty, style: TextStyle(color: t.muted)),
                  )
                : switch (_tab) {
                    AiTab.overview => AiOverviewTab(usage: u, offline: s.offline, now: _now()),
                    AiTab.tasks => AiTasksTab(
                        key: ValueKey('tasks$_round'),
                        source: s,
                        usage: u,
                        now: _now(),
                        onTerm: widget.onTerm == null
                            ? null
                            : (task) {
                                widget.onClose?.call();
                                widget.onTerm!(task);
                              }),
                    AiTab.daily => AiDailyTab(key: ValueKey('daily$_round'), source: s, usage: u, now: _now()),
                  },
          ),
        ]);
      },
    );
  }
}

/// Ten segments, one per 10% used.
class AiBar extends StatelessWidget {
  const AiBar({super.key, required this.used, required this.on, required this.off});
  final double used;
  final Color on, off;

  @override
  Widget build(BuildContext context) {
    final lit = (used / 10).round().clamp(0, 10);
    // Paper: the line colour is black, as dark as a lit segment, so an unlit segment is only a 2-high foot.
    final paper = Theme.of(context).extension<RappTokens>()?.eink ?? false;
    return Row(mainAxisSize: MainAxisSize.min, children: [
      for (var i = 0; i < 10; i++)
        if (paper && i >= lit)
          Container(
            width: 5,
            height: 10,
            margin: EdgeInsets.only(right: i == 9 ? 0 : 1),
            alignment: Alignment.bottomCenter,
            child: Container(height: 2, color: off),
          )
        else
          Container(width: 5, height: 10, margin: EdgeInsets.only(right: i == 9 ? 0 : 1), color: i < lit ? on : off),
    ]);
  }
}

/// 概览: each subscription's windows, then today / this week / this month, then today by model.
class AiOverviewTab extends StatelessWidget {
  const AiOverviewTab({super.key, required this.usage, required this.offline, required this.now});
  final AiUsage usage;
  final bool offline;
  final DateTime now;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.uiAWords;
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.text);
    final muted = small?.copyWith(color: t.muted);
    final u = usage;
    String money(AiCost c) => aiCostWord(c, currency: u.currency, perUsd: u.perUsd) ?? '—';
    final periods = [u.today, u.week, u.month];
    final anyEquiv = periods.any((p) => p?.cost.equiv != null);
    final unpriced = periods.any((p) => p?.unpriced ?? false);
    final fee = aiFeeWord(u);
    final models = u.today == null ? null : aiModelsLine(u.today!, currency: u.currency, perUsd: u.perUsd);

    Widget sub(AiSub s) {
      final name = aiProviderName(s.provider, s.name);
      final plan = s.planSource == 'auto' && s.plan == 'unknown' ? w.aiUsageDetailUnknown : aiPlanName(s.plan);
      final lines = <Widget>[];
      String? header;
      if (!s.quotaPlan) {
        lines.add(Text(s.plan == 'api' ? w.aiUsageDetailPayg : w.aiUsageDetailTokensOnly, style: muted));
      } else if (s.quotaLink == false) {
        lines.add(Text(w.aiUsageDetailQuotaUnlinked, key: Key('ai-unlinked-${s.provider}'), style: muted));
      } else if (offline) {
        lines.add(Text(w.aiUsageDetailOfflineNoQuota, style: muted));
      } else if (s.windows.isEmpty) {
        lines.add(Text(w.aiUsageDetailNoQuotaYet, style: muted));
      } else {
        // agy counts per model family with several windows each: one row per family, 「Gemini 5 小时 已恢复 · 本周
        // 用了 6%（…）」; the others one row per window.
        final rows = <(String?, List<AiWindow>)>[];
        for (final w in s.windows) {
          final i = w.model == null ? -1 : rows.indexWhere((r) => r.$1 == w.model);
          if (i < 0) {
            rows.add((w.model, [w]));
          } else {
            rows[i].$2.add(w);
          }
        }
        int? readOf(AiWindow w) => w.readAt ?? s.readAt;
        // Rows read at one time and all out of date say so once, beside the subscription's name.
        final reads = {for (final w in s.windows) readOf(w)};
        if (rows.length > 1 && reads.length == 1 && aiStaleWord(reads.single, now) != null) {
          header = '  ${w.aiUsageDetailRefreshedAgo(aiRefreshWord(reads.single!, now), aiStaleWord(reads.single, now)!)}';
        }
        // Claude counts 5 hours on every plan: a reading without that window still has its row (SF-261212-16).
        if (s.provider == 'claude' && !s.windows.any((w) => w.kind == '5h' && w.model == null)) {
          lines.add(Padding(
            padding: const EdgeInsets.symmetric(vertical: 2),
            child: Row(children: [
              SizedBox(width: 92, child: Text(aiWindowName('5h'), maxLines: 1, overflow: TextOverflow.ellipsis, style: muted)),
              AiBar(used: 0, on: t.muted, off: t.line),
              const SizedBox(width: 8),
              Expanded(child: Text(w.aiUsageDetailNotReadYet, key: const Key('ai-window-claude-5h'), style: muted)),
            ]),
          ));
        }
        for (final (model, ws) in rows) {
          final top = ws.reduce((a, b) => b.used > a.used ? b : a);
          final read = readOf(top);
          final stale = header == null ? aiStaleWord(read, now) : null;
          final grey = stale != null || header != null;
          // A reading more than 30 minutes old is grey, with when it was taken.
          final shown = ws.map((w) => w.shown).reduce(aiMaxLevel);
          final colour = grey ? t.muted : aiColour(t, shown);
          final plain = grey ? t.muted : t.text;
          String word(AiWindow x) {
            final reset = aiResetWord(x, now);
            return x.recovered
                ? w.aiUsageDetailRecovered
                : (reset.isEmpty ? w.aiUsageDetailUsed(x.used.round()) : w.aiUsageDetailUsedReset(x.used.round(), reset));
          }

          final String label, text;
          if (model == null) {
            label = aiWindowName(top.kind);
            text = word(top);
          } else {
            label = aiQuotaModel(model);
            final unused = ws.every((w) => w.used == 0 && w.resetsAt == null && !w.recovered);
            text = unused
                ? w.aiUsageDetailNeverUsed
                : ws.length == 1
                    ? '${aiWindowName(top.kind)} ${word(top)}'
                    : [
                        for (final x in ws)
                          x.recovered
                              ? w.aiUsageDetailWindowRecovered(aiWindowName(x.kind))
                              : aiResetWord(x, now).isEmpty
                                  ? w.aiUsageDetailWindowUsed(aiWindowName(x.kind), x.used.round())
                                  : w.aiUsageDetailWindowUsedReset(aiWindowName(x.kind), x.used.round(), aiResetWord(x, now)),
                      ].join(' · ');
          }
          lines.add(Padding(
            padding: const EdgeInsets.symmetric(vertical: 2),
            child: Row(children: [
              SizedBox(width: 92, child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis, style: muted)),
              AiBar(used: top.used, on: shown == AiLevel.ok ? plain : colour, off: t.line),
              const SizedBox(width: 8),
              Expanded(
                child: Text.rich(
                  TextSpan(children: [
                    TextSpan(text: text, style: small?.copyWith(color: shown == AiLevel.ok ? plain : colour)),
                    if (stale != null) TextSpan(text: '  ${w.aiUsageDetailRefreshedAgo(aiRefreshWord(read!, now), stale)}', style: muted),
                  ]),
                  key: Key('ai-window-${s.provider}-${model ?? top.kind}'),
                ),
              ),
            ]),
          ));
          for (final x in ws) {
            if (x.etaMin != null && !x.recovered) {
              lines.add(Text(w.aiUsageDetailEta(aiWindowName(x.kind), '${x.etaMin}'),
                  key: Key('ai-eta-${s.provider}-${x.kind}'), style: small?.copyWith(color: t.warn)));
            }
          }
        }
      }
      return Padding(
        padding: const EdgeInsets.only(bottom: 10),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text.rich(
            TextSpan(children: [
              TextSpan(text: '$name · $plan', style: small?.copyWith(fontWeight: FontWeight.w600)),
              if (header != null) TextSpan(text: header, style: muted),
            ]),
            key: Key('ai-sub-${s.provider}'),
          ),
          ...lines,
        ]),
      );
    }

    TableRow row(String label, List<String> values, {LocalKey? key}) => TableRow(key: key, children: [
          Padding(padding: const EdgeInsets.symmetric(vertical: 3), child: Text(label, style: muted)),
          for (final v in values)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 3),
              child: Text(v, textAlign: TextAlign.right, style: small),
            ),
        ]);
    String each(AiPeriod? p, String Function(AiPeriod) f) => p == null ? '—' : f(p);

    return SingleChildScrollView(
      key: const Key('ai-overview'),
      padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        if (u.at > 0)
          Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Text(
              switch (aiStaleWord(u.at, now)) {
                final ago? => w.aiUsageDetailRefreshedAgoNoNew(aiRefreshWord(u.at, now), ago),
                null => w.aiUsageDetailRefreshedAt(aiRefreshWord(u.at, now)),
              },
              key: const Key('ai-fresh'),
              style: aiIsStale(u.at, now) ? small?.copyWith(color: t.warn) : muted,
            ),
          ),
        if (u.backfilling) Padding(padding: const EdgeInsets.only(bottom: 8), child: Text(w.aiUsageDetailCounting, style: muted)),
        for (final s in u.subs) sub(s),
        if (u.subs.isEmpty) Padding(padding: const EdgeInsets.only(bottom: 10), child: Text(w.aiUsageDetailNoSubs, style: muted)),
        Table(
          key: const Key('ai-periods'),
          columnWidths: const {0: FlexColumnWidth(1.2)},
          children: [
            row('', [w.aiUsageDetailToday, w.aiUsageDetailThisWeek, w.aiUsageDetailThisMonth]),
            row(w.aiUsageDetailTasks, [for (final p in periods) each(p, (p) => '${p.tasks}')]),
            // 工时 first, then 忙碌, as 今日算力 says them (SF-261213-27).
            row(w.aiUsageDetailWork, [for (final p in periods) each(p, (p) => aiHours(p.workMin))], key: const ValueKey('ai-work-row')),
            row(w.aiUsageDetailBusy, [for (final p in periods) each(p, (p) => aiHours(p.busyMin))], key: const ValueKey('ai-busy-row')),
            row('token', [for (final p in periods) each(p, (p) => aiTokenWord(p.tokens.main))]),
            row(w.aiUsageDetailCacheRead, [for (final p in periods) each(p, (p) => aiTokenWord(p.tokens.cacheRead))]),
            row(w.aiUsageDetailCost, [for (final p in periods) each(p, (p) => money(p.cost))], key: const ValueKey('ai-cost-row')),
          ],
        ),
        if (fee != null)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Text(fee, key: const Key('ai-fee'), textAlign: TextAlign.right, style: small),
          ),
        if (models != null)
          Padding(padding: const EdgeInsets.only(top: 8), child: Text(models, key: const Key('ai-models'), style: small)),
        const SizedBox(height: 8),
        if (anyEquiv) Text(w.aiUsageDetailEquivNote, style: muted),
        if (u.currency != 'USD') Text(w.aiUsageDetailRateNote, style: muted),
        if (unpriced) Text(w.aiUsageDetailUnpriced, key: const Key('ai-unpriced'), style: muted),
        if (u.pricedAt != null) Text(w.aiUsageDetailPricedAt('${u.pricedAt}'), style: muted),
      ]),
    );
  }
}

enum AiRange { today, week, all }

enum AiSort { cost, work, recent }

/// The cost of a task as the subscription it ran on means it: paid for `api`, 「≈」 otherwise; 「—」 without one.
String aiTaskCost(AiUsage u, String provider, double? usd) {
  if (usd == null) return '—';
  final plan = u.sub(provider)?.plan;
  if (plan == 'none') return '—';
  return aiMoney(usd, currency: u.currency, perUsd: u.perUsd, equiv: plan != 'api');
}

/// Where a range of the 任务 tab starts.
int aiRangeSince(AiRange r, DateTime now) {
  final day = DateTime(now.year, now.month, now.day);
  return aiUnix(switch (r) {
    AiRange.today => day,
    AiRange.week => day.subtract(Duration(days: now.weekday - 1)),
    AiRange.all => day.subtract(const Duration(days: 90)),
  });
}

/// 任务: today / this week / all (90 days), by cost, work or the latest; a tap opens one.
class AiTasksTab extends StatefulWidget {
  const AiTasksTab({super.key, required this.source, required this.usage, required this.now, this.onTerm});
  final AiUsageSource source;
  final void Function(AiTask task)? onTerm;
  final AiUsage usage;
  final DateTime now;

  @override
  State<AiTasksTab> createState() => _AiTasksTabState();
}

class _AiTasksTabState extends State<AiTasksTab> {
  var _range = AiRange.today;
  var _sort = AiSort.cost;
  List<AiTask>? _tasks;
  String? _error;
  final _open = <String>{};
  var _asked = 0;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final n = ++_asked;
    setState(() {
      _tasks = null;
      _error = null;
    });
    try {
      final list = await widget.source.tasks(since: aiRangeSince(_range, widget.now));
      if (!mounted || n != _asked) return;
      setState(() => _tasks = list);
    } catch (e) {
      if (!mounted || n != _asked) return;
      setState(() => _error = aiErrorWord(e, context.uiAWords));
    }
  }

  List<AiTask> _sorted(List<AiTask> l) => [...l]..sort((a, b) => switch (_sort) {
        AiSort.cost => (b.cost ?? -1).compareTo(a.cost ?? -1),
        AiSort.work => b.workMin.compareTo(a.workMin),
        AiSort.recent => b.last.compareTo(a.last),
      });

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.text);
    final muted = small?.copyWith(color: t.muted);
    final w = context.uiAWords;
    final tasks = _tasks;
    return ListView(key: const Key('ai-tasks'), padding: const EdgeInsets.fromLTRB(16, 4, 16, 16), children: [
      Wrap(spacing: 4, runSpacing: 4, crossAxisAlignment: WrapCrossAlignment.center, children: [
        for (final (r, label) in [(AiRange.today, w.aiUsageDetailToday), (AiRange.week, w.aiUsageDetailThisWeek), (AiRange.all, w.aiUsageDetailAll90)])
          RappChoice(key: Key('ai-range-${r.name}'), label: label, selected: _range == r, onTap: () {
            if (_range == r) return;
            _range = r;
            _load();
          }),
        const SizedBox(width: 12),
        Text(w.aiUsageDetailSort, style: muted),
        for (final (s, label) in [(AiSort.cost, w.aiUsageDetailCost), (AiSort.work, w.aiUsageDetailWork), (AiSort.recent, w.aiUsageDetailRecent)])
          RappChoice(key: Key('ai-sort-${s.name}'), label: label, selected: _sort == s, onTap: () => setState(() => _sort = s)),
      ]),
      if (_error != null)
        Padding(padding: const EdgeInsets.only(top: 8), child: Text(_error!, key: const Key('ai-tasks-error'), style: muted))
      else if (tasks == null)
        Padding(padding: const EdgeInsets.only(top: 8), child: Text(w.aiUsageDetailLoading, style: muted))
      else if (tasks.isEmpty)
        Padding(padding: const EdgeInsets.only(top: 8), child: Text(w.aiUsageDetailNoTasks, style: muted))
      else ...[
        for (final task in _sorted(tasks)) _row(context, t, small, muted, task),
        if (tasks.any((x) => x.term != null))
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(widget.onTerm == null ? w.aiUsageDetailOpenTerm : w.aiUsageDetailOpenTermJump, style: muted),
          ),
      ],
    ]);
  }

  Widget _row(BuildContext context, RappTokens t, TextStyle? small, TextStyle? muted, AiTask task) {
    final u = widget.usage;
    final open = _open.contains(task.id);
    final main = task.byModel.isEmpty ? null : task.byModel.reduce((a, b) => b.tokens.main > a.tokens.main ? b : a);
    final who = [
      aiProviderName(task.provider),
      if (main != null && aiModelShort(main.model).toLowerCase() != task.provider) aiModelShort(main.model),
    ].join(' ');
    final where = [if (task.project.isNotEmpty) task.project, who].join(' · ');
    final noTokens = task.tokens.isEmpty;
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      InkWell(
        key: Key('ai-task-${task.id}'),
        borderRadius: BorderRadius.circular(t.r),
        onTap: () => setState(() => open ? _open.remove(task.id) : _open.add(task.id)),
        child: ConstrainedBox(
          constraints: BoxConstraints(minHeight: controlHeightOf(context)),
          child: Row(children: [
            SizedBox(width: 14, child: task.term == null ? null : Text('●', style: small?.copyWith(color: t.accent))),
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
                Text(task.title.isEmpty ? context.uiAWords.aiUsageDetailUntitled : task.title, maxLines: 1, overflow: TextOverflow.ellipsis, style: small),
                Text(where, maxLines: 1, overflow: TextOverflow.ellipsis, style: muted),
              ]),
            ),
            const SizedBox(width: 8),
            SizedBox(width: 44, child: Text(aiHours(task.workMin), textAlign: TextAlign.right, style: small)),
            SizedBox(width: 48, child: Text(noTokens ? '—' : aiTokenWord(task.tokens.main), textAlign: TextAlign.right, style: small)),
            SizedBox(
              width: 72,
              child: Text(aiTaskCost(u, task.provider, task.cost), textAlign: TextAlign.right, style: small),
            ),
            Icon(open ? Icons.expand_less : Icons.chevron_right, size: 16, color: t.muted),
          ]),
        ),
      ),
      if (open) _opened(t, small, muted, task),
    ]);
  }

  Widget _opened(RappTokens t, TextStyle? small, TextStyle? muted, AiTask task) {
    final u = widget.usage;
    final w = context.uiAWords;
    String when(int s) {
      final d = aiTime(s);
      return '${d.month}-${d.day} ${aiClock(d)}';
    }

    String toks(AiTokens k) => w.aiUsageDetailTokens(
        aiTokenWord(k.input), aiTokenWord(k.cacheWrite), aiTokenWord(k.cacheRead), aiTokenWord(k.output));
    return Padding(
      key: Key('ai-task-open-${task.id}'),
      padding: const EdgeInsets.fromLTRB(14, 0, 0, 10),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(w.aiUsageDetailStartLast(when(task.start), when(task.last)), style: muted),
        const SizedBox(height: 4),
        SizedBox(height: 8, child: CustomPaint(painter: AiSegmentsPainter(task, t.accent, t.line, thin: t.eink))),
        const SizedBox(height: 4),
        if (task.tokens.isEmpty)
          Text(w.aiUsageDetailNoTokens, style: muted)
        else
          for (final m in task.byModel)
            Text(
                w.aiUsageDetailModelLine('${aiProviderName(m.provider)} ${aiModelShort(m.model)}', toks(m.tokens),
                    aiTaskCost(u, m.provider, m.usd)),
                style: small),
        if (task.subTokens != null)
          Text(w.aiUsageDetailSubtasks(aiTokenWord(task.subTokens!.main), aiTaskCost(u, task.provider, task.subUsd)),
              key: Key('ai-task-sub-${task.id}'), style: muted),
        if (task.cwd.isNotEmpty) Text(task.cwd, maxLines: 1, overflow: TextOverflow.ellipsis, style: muted),
        if (task.term != null && widget.onTerm != null)
          Align(
            alignment: Alignment.centerLeft,
            child: RappButton.secondary(
                key: Key('ai-task-term-${task.id}'), label: w.aiUsageDetailGoToTerm, onPressed: () => widget.onTerm!(task)),
          ),
      ]),
    );
  }
}

/// A task's work segments as a time bar from its start to its last activity. [thin] (Paper): the bar under them is a
/// 2-high line, not a solid black band.
class AiSegmentsPainter extends CustomPainter {
  AiSegmentsPainter(this.task, this.on, this.off, {this.thin = false});
  final AiTask task;
  final Color on, off;
  final bool thin;

  @override
  void paint(Canvas canvas, Size size) {
    final r = Radius.circular(size.height / 2);
    if (thin) {
      canvas.drawRect(Rect.fromLTWH(0, size.height / 2 - 1, size.width, 2), Paint()..color = off);
    } else {
      canvas.drawRRect(RRect.fromRectAndRadius(Offset.zero & size, r), Paint()..color = off);
    }
    final span = math.max(1, task.last - task.start);
    final p = Paint()..color = on;
    for (final (s, e) in task.segments) {
      final x0 = size.width * ((s - task.start) / span).clamp(0.0, 1.0);
      final x1 = size.width * ((e - task.start) / span).clamp(0.0, 1.0);
      canvas.drawRRect(RRect.fromRectAndRadius(Rect.fromLTRB(x0, 0, math.max(x1, x0 + 2), size.height), r), p);
    }
  }

  @override
  bool shouldRepaint(AiSegmentsPainter old) => old.task != task || old.on != on || old.off != off || old.thin != thin;
}

enum AiMetric { cost, tokens, work }

/// The most daily rows the service keeps: two years.
const aiDailyMax = 730;

/// 每天: the last 30 days as bars (cost, or tokens, or work), the rows under them; earlier months a page each, back two
/// years.
class AiDailyTab extends StatefulWidget {
  const AiDailyTab({super.key, required this.source, required this.usage, required this.now});
  final AiUsageSource source;
  final AiUsage usage;
  final DateTime now;

  @override
  State<AiDailyTab> createState() => _AiDailyTabState();
}

class _AiDailyTabState extends State<AiDailyTab> {
  /// 0 is the last 30 days; 1 the month before this one, and so on.
  var _page = 0;
  var _metric = AiMetric.cost;
  AiDaily? _daily;
  var _have = 0;
  String? _error;
  var _loading = false;
  DateTime? _picked;

  DateTime get _today => DateTime(widget.now.year, widget.now.month, widget.now.day);

  /// The days page [p] shows, oldest first.
  List<DateTime> _days(int p) {
    if (p == 0) return [for (var i = 29; i >= 0; i--) DateTime(_today.year, _today.month, _today.day - i)];
    final first = DateTime(_today.year, _today.month - p, 1);
    final next = DateTime(first.year, first.month + 1, 1);
    return [for (var d = first; d.isBefore(next); d = DateTime(d.year, d.month, d.day + 1)) d];
  }

  String _title(int p) {
    final w = context.uiAWords;
    if (p == 0) return w.aiUsageDetailLast30;
    final m = DateTime(_today.year, _today.month - p, 1);
    return w.aiUsageDetailMonth(m.year, m.month);
  }

  /// How many days back page [p] reaches.
  int _need(int p) => math.min(aiDailyMax, _today.difference(_days(p).first).inDays + 1);

  int get _maxPage {
    var p = 0;
    while (p < 25 && _today.difference(_days(p + 1).first).inDays < aiDailyMax) {
      p++;
    }
    return p;
  }

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final need = _need(_page);
    if (_daily != null && _have >= need) return;
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final d = await widget.source.daily(need);
      if (!mounted) return;
      setState(() {
        _daily = d;
        _have = need;
        _loading = false;
      });
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _error = aiErrorWord(e, context.uiAWords);
        _loading = false;
      });
    }
  }

  void _go(int p) {
    setState(() {
      _page = p;
      _picked = null;
    });
    _load();
  }

  double _value(AiPeriod? r) => r == null
      ? 0
      : switch (_metric) {
          AiMetric.cost => r.cost.total,
          AiMetric.tokens => r.tokens.main.toDouble(),
          AiMetric.work => r.workMin.toDouble(),
        };

  String _valueWord(AiPeriod? r, AiDaily d) {
    if (r == null) return '—';
    return switch (_metric) {
      AiMetric.cost => aiCostWord(r.cost, currency: d.currency, perUsd: d.perUsd) ?? '—',
      AiMetric.tokens => aiTokenWord(r.tokens.main),
      AiMetric.work => aiHours(r.workMin),
    };
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.text);
    final muted = small?.copyWith(color: t.muted);
    final w = context.uiAWords;
    final d = _daily;
    final days = _days(_page);
    final byDate = <String, AiPeriod>{
      for (final r in d?.days ?? const <AiPeriod>[])
        if (r.day case final day?) _key(day): r,
    };
    final rows = [for (final day in days.reversed) if (byDate[_key(day)] case final r?) (day, r)];
    final values = [for (final day in days) _value(byDate[_key(day)])];
    final picked = _picked;
    final total = AiPeriod.sum(rows.map((x) => x.$2));
    final totalLabel =
        _page == 0 ? w.aiUsageDetailTotal30 : w.aiUsageDetailMonthTotal(DateTime(_today.year, _today.month - _page, 1).month);

    TableRow line(List<String> cells, {LocalKey? key, bool head = false}) => TableRow(key: key, children: [
          for (final (i, c) in cells.indexed)
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 3),
              child: Text(c, textAlign: i == 0 ? TextAlign.left : TextAlign.right, style: head ? muted : small),
            ),
        ]);

    return ListView(key: const Key('ai-daily'), padding: const EdgeInsets.fromLTRB(16, 4, 16, 16), children: [
      Row(children: [
        IconButton(
          key: const Key('ai-daily-older'),
          tooltip: w.aiUsageDetailOlder,
          onPressed: _page < _maxPage ? () => _go(_page + 1) : null,
          icon: const Icon(Icons.chevron_left, size: 18),
        ),
        Expanded(child: Text(_title(_page), key: const Key('ai-daily-title'), textAlign: TextAlign.center, style: small)),
        IconButton(
          key: const Key('ai-daily-newer'),
          tooltip: w.aiUsageDetailNewer,
          onPressed: _page > 0 ? () => _go(_page - 1) : null,
          icon: const Icon(Icons.chevron_right, size: 18),
        ),
      ]),
      Wrap(spacing: 4, children: [
        for (final (m, label) in [(AiMetric.cost, w.aiUsageDetailCost), (AiMetric.tokens, 'token'), (AiMetric.work, w.aiUsageDetailWork)])
          RappChoice(key: Key('ai-metric-${m.name}'), label: label, selected: _metric == m, onTap: () => setState(() => _metric = m)),
      ]),
      if (_error != null)
        Text(_error!, key: const Key('ai-daily-error'), style: muted)
      else if (d == null || _loading)
        Text(w.aiUsageDetailLoading, style: muted)
      else ...[
        SizedBox(
          height: 18,
          child: Text(
            picked == null ? w.aiUsageDetailPickBar : '${aiDayWord(picked)} · ${_valueWord(byDate[_key(picked)], d)}',
            key: const Key('ai-daily-picked'),
            style: picked == null ? muted : small,
          ),
        ),
        LayoutBuilder(builder: (context, c) {
          final bw = c.maxWidth / days.length;
          return GestureDetector(
            key: const Key('ai-daily-chart'),
            behavior: HitTestBehavior.opaque,
            onTapDown: (e) {
              final i = (e.localPosition.dx / bw).floor().clamp(0, days.length - 1);
              setState(() => _picked = days[i]);
            },
            child: CustomPaint(
              size: Size(c.maxWidth, 96),
              painter: AiBarsPainter(values,
                  on: t.accent, picked: picked == null ? null : days.indexOf(picked), base: t.line, pickedColour: t.text,
                  baseWidth: t.eink ? t.stroke : 0),
            ),
          );
        }),
        Row(children: [
          Text(aiDayWord(days.first).substring(0, 5), style: muted),
          const Spacer(),
          Text(aiDayWord(days.last).substring(0, 5), style: muted),
        ]),
        const SizedBox(height: 8),
        if (rows.isEmpty)
          Text(w.aiUsageDetailNoRecords, style: muted)
        else
          Table(
            key: const Key('ai-daily-table'),
            columnWidths: const {0: FlexColumnWidth(1.6), 5: FlexColumnWidth(1.6)},
            children: [
              line([w.aiUsageDetailDate, w.aiUsageDetailTasks, w.aiUsageDetailWork, w.aiUsageDetailBusy, 'token', w.aiUsageDetailCost],
                  head: true),
              for (final (day, r) in rows)
                line([
                  aiDayWord(day),
                  '${r.tasks}',
                  aiHours(r.workMin),
                  aiHours(r.busyMin),
                  r.tokens.isEmpty ? '—' : aiTokenWord(r.tokens.main),
                  aiCostWord(r.cost, currency: d.currency, perUsd: d.perUsd) ?? '—',
                ], key: ValueKey('ai-day-${_key(day)}')),
              line([
                totalLabel,
                '${total.tasks}',
                aiHours(total.workMin),
                aiHours(total.busyMin),
                aiTokenWord(total.tokens.main),
                aiCostWord(total.cost, currency: d.currency, perUsd: d.perUsd) ?? '—',
              ], key: const ValueKey('ai-daily-total')),
            ],
          ),
        if (rows.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 4),
            child: Text(w.aiUsageDetailCacheReadApart(aiTokenWord(total.tokens.cacheRead)), style: muted),
          ),
      ],
    ]);
  }

  static String _key(DateTime d) => '${d.year}-${d.month}-${d.day}';
}

/// One bar per day, the tallest the full height; a day with nothing has none. [picked] is drawn in [pickedColour].
class AiBarsPainter extends CustomPainter {
  AiBarsPainter(this.values, {required this.on, required this.base, this.picked, required this.pickedColour, this.baseWidth = 0});
  final List<double> values;
  final Color on, base, pickedColour;
  final int? picked;

  /// The base line's width: 0 is a hairline; Paper gives 2.
  final double baseWidth;

  @override
  void paint(Canvas canvas, Size size) {
    if (values.isEmpty) return;
    final top = values.reduce(math.max);
    final w = size.width / values.length;
    final y = size.height - math.max(.5, baseWidth / 2);
    canvas.drawLine(Offset(0, y), Offset(size.width, y), Paint()
      ..color = base
      ..strokeWidth = baseWidth);
    if (top <= 0) return;
    for (final (i, v) in values.indexed) {
      if (v <= 0) continue;
      final h = math.max(2.0, (size.height - 1) * v / top);
      final rect = Rect.fromLTWH(i * w + 1, size.height - 1 - h, math.max(1, w - 2), h);
      canvas.drawRRect(
        RRect.fromRectAndCorners(rect, topLeft: const Radius.circular(2), topRight: const Radius.circular(2)),
        Paint()..color = i == picked ? pickedColour : on,
      );
    }
  }

  @override
  bool shouldRepaint(AiBarsPainter old) =>
      old.picked != picked || old.on != on || old.baseWidth != baseWidth || old.values.length != values.length || !_same(old.values, values);

  static bool _same(List<double> a, List<double> b) {
    for (var i = 0; i < a.length; i++) {
      if (a[i] != b[i]) return false;
    }
    return true;
  }
}
