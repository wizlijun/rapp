// 设置里的「同步」：设备之间的数据经中心服务同步到了哪一步（同步规格 §7.4），中心服务占了多少、太大时去清理（§7.10），
// 网里多开了中心服务时提醒并能关掉（§7.9），状态规则的历史版本（§7.5）。
import 'dart:async';

import 'package:flutter/material.dart';

import '../hub_client.dart' show PortMap;
import '../quick/quick_sync.dart';
import '../state/center_part.dart';
import '../state/rules_sync.dart';
import '../ui/alert_marks.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart' show BusyMark, ControlMetrics;
import 'section_card.dart';
import '../ui/popup_motion.dart';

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

const _blockNames = {'prefs': '设置', 'inputs': '输入历史', 'pins': '钉住的文字', 'rules': '状态规则', 'state': '状态', 'devices': '设备名', 'gather': '项目数据'};

String _stateText(SyncState s, DateTime? since) => switch (s) {
      SyncState.synced => '已同步',
      SyncState.pending => since == null ? '有改动还没交上去' : '有改动还没交上去（${DateTime.now().difference(since).inMinutes} 分钟）',
      SyncState.local => '只存在本机',
      SyncState.old => '只存在本机（中心服务太旧）',
      SyncState.waiting => '连不上中心服务，连上后同步',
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

  List<SyncItem> _items() {
    final q = _s.quickSync;
    return [
      if (q != null)
        SyncItem(
          '常用语、命令、星标、键盘布局',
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
        final host = _s.quickSync?.hostId;
        final size = sync?.centerSize ?? const <String, int>{};
        final total = size.values.fold(0, (a, b) => a + b);
        final over = sizeOver(size);
        final others = host == null ? const <String>[] : [for (final c in _centers) if (c != host) c];
        return SectionCard(title: '同步', children: [
          Text(host == null ? '设备之间的数据经中心服务同步' : '正在用 ${_s.deviceName(host)} 上的中心服务', style: small),
          const SizedBox(height: 8),
          for (final it in _items())
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 2),
              child: Row(children: [
                Expanded(child: Text(it.label)),
                Text(_stateText(it.state, it.since), style: small),
              ]),
            ),
          if (others.isNotEmpty) ...[
            const SizedBox(height: 8),
            for (final id in others)
              Row(children: [
                Expanded(
                  child: alertText(context, '${_s.deviceName(id)} 上也开着中心服务，各设备可能连到不同的那个，设置会对不上',
                      key: Key('sync-other-center-$id'), style: small, plain: Theme.of(context).colorScheme.error),
                ),
                if (widget.turnOff != null)
                  _button(context, '关掉它', () async {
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
              Text('中心服务的数据有 ${bytesText(total)}', style: small)
            else
              alertText(context, '中心服务的数据有 ${bytesText(total)}，占得比较多，可以清理一下',
                  key: const Key('sync-size-over'), style: small, plain: Theme.of(context).colorScheme.error),
          ],
          const SizedBox(height: 4),
          Wrap(spacing: 8, children: [
            _button(context, '清理…',
                sync == null ? null : () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => CleanupPage(state: _s)))),
            _button(context, '状态规则的历史版本…',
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
          TextButton(onPressed: () => Navigator.pop(c, false), child: const Text('取消')),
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
    if (!await _confirm(context, '删掉 $month 以前的输入历史？所有设备上都会删掉，删了找不回来。', '删掉')) return;
    final n = await widget.state.inputsSync.drop(month);
    if (!mounted) return;
    setState(() => _done = n == null ? '没删成，稍后再试' : '删掉了 $n 条');
    unawaited(_load());
  }

  @override
  Widget build(BuildContext context) {
    final size = widget.state.stateSync?.centerSize ?? const <String, int>{};
    final small = Theme.of(context).textTheme.bodySmall;
    final months = _months;
    return Scaffold(
      appBar: AppBar(title: const Text('清理中心服务的数据')),
      body: ListView(padding: const EdgeInsets.all(16), children: [
        for (final e in size.entries) Text('${_blockNames[e.key] ?? e.key}：${bytesText(e.value)}'),
        const SizedBox(height: 16),
        Text('输入历史', style: Theme.of(context).textTheme.titleMedium),
        Text('选一个月份，删掉它以前的全部输入历史。', style: small),
        if (months == null) const Padding(padding: EdgeInsets.all(8), child: Text('读取中…')),
        if (months != null && months.isEmpty) Text('中心服务上没有输入历史', style: small),
        if (months != null)
          for (final m in months)
            ListTile(
              dense: true,
              contentPadding: EdgeInsets.zero,
              title: Text('${m.month}：${m.count} 条，${bytesText(m.bytes)}'),
              trailing: TextButton(onPressed: () => _drop(m.month), child: Text('删掉 ${m.month} 以前的')),
            ),
        if (_done != null) Text(_done!, style: small),
        const SizedBox(height: 16),
        Text('钉住的文字', style: Theme.of(context).textTheme.titleMedium),
        Text('在剪贴板里取消固定，所有设备上都会删掉。', style: small),
        const SizedBox(height: 16),
        Text('状态规则的旧版本', style: Theme.of(context).textTheme.titleMedium),
        TextButton(
          onPressed: () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => RulesHistoryPage(state: widget.state))),
          child: const Text('打开状态规则的历史版本…'),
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
    await showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        title: Text('$name · ${_when(v.at)}'),
        content: SingleChildScrollView(child: SelectableText(text ?? (v.deleted ? '（这一版是删除）' : '读不到这一版'))),
        actions: [
          TextButton(onPressed: () => Navigator.pop(c), child: const Text('关')),
          if (text != null)
            TextButton(
              onPressed: () async {
                Navigator.pop(c);
                final ok = await _rules.restore(name, text);
                if (mounted) {
                  ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(ok ? '已恢复这一版' : '没恢复成')));
                  unawaited(_show(name));
                }
              },
              child: const Text('恢复这一版'),
            ),
        ],
      ),
    );
  }

  Future<void> _dropBefore(String name, RuleVersion v) async {
    if (!await _confirm(context, '删掉 ${_when(v.at)} 以前的旧版本？当前在用的那一版不会删。', '删掉')) return;
    final n = await _rules.dropBefore(name, v.at);
    if (!mounted) return;
    ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(n == null ? '没删成' : '删掉了 $n 个旧版本')));
    unawaited(_show(name));
  }

  @override
  Widget build(BuildContext context) {
    final small = Theme.of(context).textTheme.bodySmall;
    final open = _open, versions = _versions;
    return Scaffold(
      appBar: AppBar(title: Text(open ?? '状态规则的历史版本')),
      body: !_rules.available
          ? const Center(child: Text('连上支持历史版本的中心服务后才能看'))
          : open == null
              ? ListView(children: [
                  if (_packs().isEmpty) const Padding(padding: EdgeInsets.all(16), child: Text('还没有我的状态规则')),
                  for (final p in _packs()) ListTile(title: Text(p), onTap: () => _show(p)),
                ])
              : versions == null
                  ? const Center(child: BusyMark(spinner: CircularProgressIndicator()))
                  : ListView(children: [
                      ListTile(leading: const Icon(Icons.arrow_back), title: const Text('全部规则'), onTap: () => setState(() => _open = null)),
                      for (final (i, v) in versions.indexed)
                        ListTile(
                          title: Text('${_when(v.at)}${i == 0 ? '（在用）' : ''}${v.deleted ? '（删除）' : ''}'),
                          subtitle: Text(widget.state.deviceName(v.device), style: small),
                          onTap: () => _view(open, v),
                          trailing: i == 0
                              ? null
                              : IconButton(
                                  tooltip: '删掉这一版以前的旧版本',
                                  icon: const Icon(Icons.delete_sweep_outlined),
                                  onPressed: () => _dropBefore(open, v),
                                ),
                        ),
                    ]),
    );
  }
}
