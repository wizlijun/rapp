// 设置里的「同步」：设备之间的数据经中心服务同步到了哪一步（同步规格 §7.4），中心服务占了多少、太大时去清理（§7.10），
// 网里多开了中心服务时提醒并能关掉（§7.9），状态规则的历史版本（§7.5）。
import 'dart:async';

import 'package:flutter/material.dart';

import '../hub_client.dart' show PortMap;
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../quick/quick_sync.dart';
import '../state/center_part.dart';
import '../state/rules_sync.dart';
import '../ui/alert_marks.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart' show BusyMark, ControlMetrics;
import 'section_card.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

/// Where a reminder starts (bytes), per builtin and for all of them (§7.10).
const centerSizeLines = {'prefs': 16 << 20, 'inputs': 500 << 20, 'pins': 64 << 20, 'rules': 64 << 20, 'gather': 500 << 20};
const centerSizeTotalLine = 1 << 30;

String bytesText(int b) {
  if (b < 1024) return '$b B';
  if (b < 1 << 20) return '${(b / 1024).toStringAsFixed(0)} KB';
  if (b < 1 << 30) return '${(b / (1 << 20)).toStringAsFixed(1)} MB';
  return '${(b / (1 << 30)).toStringAsFixed(2)} GB';
}

/// The lines crossed by [size] (`total` and builtin names).
Set<String> sizeOver(Map<String, int> size) {
  final over = <String>{};
  var total = 0;
  for (final e in size.entries) {
    total += e.value;
    final line = centerSizeLines[e.key];
    if (line != null && e.value > line) over.add(e.key);
  }
  if (total > centerSizeTotalLine) over.add('total');
  return over;
}

/// The device ids in an IPC `state` reply's `sinks`.
List<String> sinkIds(Map<String, Object?> reply) => [
      for (final s in (reply['sinks'] is List ? reply['sinks'] as List : const []))
        if (s is Map && s['id'] is String) s['id'] as String,
    ];

/// The devices whose center service this device has a share of (mobile: the hub's maps).
List<String> centerIdsOf(List<PortMap> maps) => {for (final p in maps) if (p.kind == 'state') p.id}.toList()..sort();

/// A builtin's name (its id in the center service) in words; null for one not known here.
String? _blockName(String id, PagesL10n w) => switch (id) {
      'prefs' => w.syncBlockPrefs,
      'inputs' => w.syncBlockInputs,
      'pins' => w.syncBlockPins,
      'rules' => w.syncBlockRules,
      'state' => w.syncBlockState,
      'devices' => w.syncBlockDevices,
      'gather' => w.syncBlockGather,
      'who' => w.syncBlockWho,
      _ => null,
    };

String _stateText(SyncState s, DateTime? since, PagesL10n w) => switch (s) {
      SyncState.synced => w.syncSynced,
      SyncState.pending => since == null ? w.syncPending : w.syncPendingFor(DateTime.now().difference(since).inMinutes),
      SyncState.local => w.syncLocal,
      SyncState.old => w.syncOld,
      SyncState.waiting => w.syncWaiting,
    };

class SyncSection extends StatefulWidget {
  const SyncSection({super.key, required this.state, this.centers, this.turnOff});
  final MainState state;

  /// The devices that run a center service, as this device knows them.
  final Future<List<String>> Function()? centers;

  /// Turns off the center service on device [id].
  final Future<void> Function(String id)? turnOff;

  @override
  State<SyncSection> createState() => _SyncSectionState();
}

/// A text button as tall as the page asks (the phone's 56, ControlMetrics), else as ever.
Widget _button(BuildContext context, String label, VoidCallback? onPressed) {
  final h = ControlMetrics.maybeOf(context)?.minHeight;
  return TextButton(
    style: h == null ? null : TextButton.styleFrom(minimumSize: Size(0, h)),
    onPressed: onPressed,
    child: Text(label),
  );
}

class _SyncSectionState extends State<SyncSection> {
  List<String> _centers = const [];
  Timer? _timer;

  MainState get _s => widget.state;

  @override
  void initState() {
    super.initState();
    _look();
    _timer = Timer.periodic(const Duration(seconds: 30), (_) => _look());
  }

  @override
  void dispose() {
    _timer?.cancel();
    super.dispose();
  }

  Future<void> _look() async {
    final f = widget.centers;
    if (f == null) return;
    try {
      final c = await f();
      if (mounted) setState(() => _centers = c);
    } catch (_) {}
  }

  List<SyncItem> _items(PagesL10n w) {
    final q = _s.quickSync;
    return [
      if (q != null)
        SyncItem(
          w.syncQuickItems,
          switch (q.status) {
            QuickSyncStatus.synced => SyncState.synced,
            QuickSyncStatus.local => SyncState.local,
            QuickSyncStatus.waiting => SyncState.waiting,
          },
        ),
      ..._s.docSync.items,
      ..._s.rulesSync.items,
      ..._s.inputsSync.items,
      ..._s.pinsSync.items,
    ];
  }

  @override
  Widget build(BuildContext context) {
    final sync = _s.stateSync;
    return ListenableBuilder(
      listenable: Listenable.merge([_s, ?sync, ?_s.quickSync, _s.docSync, _s.rulesSync, _s.inputsSync, _s.pinsSync]),
      builder: (context, _) {
        final small = Theme.of(context).textTheme.bodySmall;
        final w = context.pagesWords;
        final host = _s.quickSync?.hostId;
        final size = sync?.centerSize ?? const <String, int>{};
        final total = size.values.fold(0, (a, b) => a + b);
        final over = sizeOver(size);
        final others = host == null ? const <String>[] : [for (final c in _centers) if (c != host) c];
        return SectionCard(title: w.syncTitle, children: [
          Text(host == null ? w.syncViaCenter : w.syncUsingCenter(_s.deviceName(host)), style: small),
          const SizedBox(height: 8),
          for (final it in _items(w))
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 2),
              child: Row(children: [
                Expanded(child: Text(it.label)),
                Text(_stateText(it.state, it.since, w), style: small),
              ]),
            ),
          if (others.isNotEmpty) ...[
            const SizedBox(height: 8),
            for (final id in others)
              Row(children: [
                Expanded(
                  child: alertText(context, w.syncOtherCenter(_s.deviceName(id)),
                      key: Key('sync-other-center-$id'), style: small, plain: Theme.of(context).colorScheme.error),
                ),
                if (widget.turnOff != null)
                  _button(context, w.syncTurnItOff, () async {
                    try {
                      await widget.turnOff!(id);
                    } catch (_) {}
                    unawaited(_look());
                  }),
              ]),
          ],
          if (size.isNotEmpty) ...[
            const SizedBox(height: 8),
            if (over.isEmpty)
              Text(w.syncCenterSize(bytesText(total)), style: small)
            else
              alertText(context, w.syncCenterSizeOver(bytesText(total)),
                  key: const Key('sync-size-over'), style: small, plain: Theme.of(context).colorScheme.error),
          ],
          const SizedBox(height: 4),
          Wrap(spacing: 8, children: [
            _button(context, w.syncCleanup,
                sync == null ? null : () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => CleanupPage(state: _s)))),
            _button(context, w.syncRulesHistory,
                () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => RulesHistoryPage(state: _s)))),
          ]),
        ]);
      },
    );
  }
}

String _when(int ms) {
  final d = DateTime.fromMillisecondsSinceEpoch(ms);
  String p(int v) => v.toString().padLeft(2, '0');
  return '${d.year}-${p(d.month)}-${p(d.day)} ${p(d.hour)}:${p(d.minute)}';
}

Future<bool> _confirm(BuildContext context, String text, String action) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        content: Text(text),
        actions: [
          TextButton(onPressed: () => Navigator.pop(c, false), child: Text(c.commonWords.cancel)),
          TextButton(onPressed: () => Navigator.pop(c, true), child: Text(action)),
        ],
      ),
    ) ==
    true;

/// 清理（§7.10）：只在用户点了、确认了才删。
class CleanupPage extends StatefulWidget {
  const CleanupPage({super.key, required this.state});
  final MainState state;

  @override
  State<CleanupPage> createState() => _CleanupPageState();
}

class _CleanupPageState extends State<CleanupPage> {
  List<({String month, int count, int bytes})>? _months;
  String? _done;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    final m = await widget.state.inputsSync.months();
    if (mounted) setState(() => _months = m);
  }

  Future<void> _drop(String month) async {
    final w = context.pagesWords;
    if (!await _confirm(context, w.syncDropInputsConfirm(month), w.syncDelete)) return;
    final n = await widget.state.inputsSync.drop(month);
    if (!mounted) return;
    setState(() => _done = n == null ? w.syncDropFailed : w.syncDroppedEntries(n));
    unawaited(_load());
  }

  @override
  Widget build(BuildContext context) {
    final size = widget.state.stateSync?.centerSize ?? const <String, int>{};
    final small = Theme.of(context).textTheme.bodySmall;
    final months = _months;
    final w = context.pagesWords;
    return Scaffold(
      appBar: AppBar(title: Text(w.syncCleanupTitle)),
      body: ListView(padding: const EdgeInsets.all(16), children: [
        for (final e in size.entries) Text(w.syncBlockSize(_blockName(e.key, w) ?? e.key, bytesText(e.value))),
        const SizedBox(height: 16),
        Text(w.syncBlockInputs, style: Theme.of(context).textTheme.titleMedium),
        Text(w.syncInputsHint, style: small),
        if (months == null) Padding(padding: const EdgeInsets.all(8), child: Text(w.syncLoading)),
        if (months != null && months.isEmpty) Text(w.syncNoInputs, style: small),
        if (months != null)
          for (final m in months)
            ListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              title: Text(w.syncMonthLine(m.month, m.count, bytesText(m.bytes))),
              trailing: TextButton(onPressed: () => _drop(m.month), child: Text(w.syncDropBeforeMonth(m.month))),
            ),
        if (_done != null) Text(_done!, style: small),
        const SizedBox(height: 16),
        Text(w.syncBlockPins, style: Theme.of(context).textTheme.titleMedium),
        Text(w.syncPinsHint, style: small),
        const SizedBox(height: 16),
        Text(w.syncOldRules, style: Theme.of(context).textTheme.titleMedium),
        TextButton(
          onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => RulesHistoryPage(state: widget.state))),
          child: Text(w.syncOpenRulesHistory),
        ),
      ]),
    );
  }
}

/// 状态规则的历史版本（§7.5）：每个包的每一版，能看、能恢复，也能删掉某一版以前的旧版本。
class RulesHistoryPage extends StatefulWidget {
  const RulesHistoryPage({super.key, required this.state});
  final MainState state;

  @override
  State<RulesHistoryPage> createState() => _RulesHistoryPageState();
}

class _RulesHistoryPageState extends State<RulesHistoryPage> {
  String? _open;
  List<RuleVersion>? _versions;

  RulesSync get _rules => widget.state.rulesSync;

  List<String> _packs() => _rules.packNames();

  Future<void> _show(String name) async {
    setState(() {
      _open = name;
      _versions = null;
    });
    final v = await _rules.history(name);
    if (mounted && _open == name) setState(() => _versions = v);
  }

  Future<void> _view(String name, RuleVersion v) async {
    final text = await _rules.version(name, v);
    if (!mounted) return;
    final w = context.pagesWords;
    await showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        title: Text('$name · ${_when(v.at)}'),
        content: SingleChildScrollView(child: SelectableText(text ?? (v.deleted ? w.syncVersionDeleted : w.syncVersionUnreadable))),
        actions: [
          TextButton(onPressed: () => Navigator.pop(c), child: Text(c.commonWords.close)),
          if (text != null)
            TextButton(
              onPressed: () async {
                Navigator.pop(c);
                final ok = await _rules.restore(name, text);
                if (mounted) {
                  sayBar(ScaffoldMessenger.of(context), ok ? w.syncRestored : w.syncRestoreFailed);
                  unawaited(_show(name));
                }
              },
              child: Text(w.syncRestore),
            ),
        ],
      ),
    );
  }

  Future<void> _dropBefore(String name, RuleVersion v) async {
    final w = context.pagesWords;
    if (!await _confirm(context, w.syncDropVersionsConfirm(_when(v.at)), w.syncDelete)) return;
    final n = await _rules.dropBefore(name, v.at);
    if (!mounted) return;
    sayBar(ScaffoldMessenger.of(context), n == null ? w.syncDropVersionsFailed : w.syncDroppedVersions(n));
    unawaited(_show(name));
  }

  @override
  Widget build(BuildContext context) {
    final small = Theme.of(context).textTheme.bodySmall;
    final open = _open, versions = _versions;
    final w = context.pagesWords;
    return Scaffold(
      appBar: AppBar(title: Text(open ?? w.syncRulesHistoryTitle)),
      body: !_rules.available
          ? Center(child: Text(w.syncHistoryNeedsCenter))
          : open == null
              ? ListView(children: [
                  if (_packs().isEmpty) Padding(padding: const EdgeInsets.all(16), child: Text(w.syncNoRules)),
                  for (final p in _packs()) ListTile(title: Text(p), onTap: () => _show(p)),
                ])
              : versions == null
                  ? const Center(child: BusyMark(spinner: CircularProgressIndicator()))
                  : ListView(children: [
                      ListTile(leading: const Icon(Icons.arrow_back), title: Text(w.syncAllRules), onTap: () => setState(() => _open = null)),
                      for (final (i, v) in versions.indexed)
                        ListTile(
                          title: Text('${_when(v.at)}${i == 0 ? w.syncVersionInUse : ''}${v.deleted ? w.syncVersionDeletedMark : ''}'),
                          subtitle: Text(widget.state.deviceName(v.device), style: small),
                          onTap: () => _view(open, v),
                          trailing: i == 0
                              ? null
                              : IconButton(
                                  tooltip: w.syncDropBeforeTooltip,
                                  icon: const Icon(Icons.delete_sweep_outlined),
                                  onPressed: () => _dropBefore(open, v),
                                ),
                        ),
                    ]),
    );
  }
}
