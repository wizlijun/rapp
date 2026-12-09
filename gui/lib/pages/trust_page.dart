// 全局设置 → 放行 (exec-permission spec §4.3, §4.9): what a device's Host may do without asking. Above, the kinds that are
// open (each can be closed) and the 4 classes (each can be opened); below, the latest records, each with
// 「放开这一类」. What is always asked has no button anywhere. On the phone 设置 → 放行 lists the devices first.
import 'package:flutter/material.dart';

import '../hub_client.dart' show HubHost;
import '../trust_model.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';

const trustNote = '放开的种类只对这台的 Host 生效，别的终端照样要问你。追不回的删改、花钱、以你的名义对外、改安全设置本身，这 4 类永远要问，放不开。';

Future<void> openTrustPage(BuildContext context, TrustSource source) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => TrustPage(source: source)));

/// This machine's page; null when this app has no service of its own here.
TrustSource? localTrustSource(MainState state) {
  final id = state.localLoadId;
  if (id == null) return null;
  return LocalTrustSource(state.data.localDir,
      deviceName: '本机', deviceId: id, hostName: () => hostComponentName(state.monitor?.components));
}

Future<void> openTrustDevicesPage(BuildContext context, MainState state) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => TrustDevicesPage(state: state)));

/// The devices to open a page of: this machine (when it has a service) and every device this app knows.
class TrustDevicesPage extends StatelessWidget {
  const TrustDevicesPage({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final hub = state.hub;
    final rows = <(String, TrustSource)>[
      if (localTrustSource(state) case final s?) ('本机', s),
      if (hub != null)
        for (final HubHost h in hub.hosts)
          if (h.id != state.localLoadId) (state.deviceName(h.id), HubTrustSource(hub, h.id, deviceName: state.deviceName(h.id))),
    ];
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text('放行', style: TextStyle(color: t.text))),
      body: ListView(padding: const EdgeInsets.all(16), children: [
        if (rows.isEmpty) Text('还没有设备', style: TextStyle(color: t.muted)),
        for (final (name, s) in rows)
          ListTile(
            key: Key('trust-device-$name'),
            title: Text(name, style: TextStyle(color: t.text)),
            trailing: Icon(Icons.chevron_right, color: t.muted),
            onTap: () => openTrustPage(context, s),
          ),
        const SizedBox(height: 16),
        Text(trustNote, style: TextStyle(color: t.muted)),
      ]),
    );
  }
}

class TrustPage extends StatefulWidget {
  const TrustPage({super.key, required this.source});
  final TrustSource source;

  @override
  State<TrustPage> createState() => _TrustPageState();
}

class _TrustPageState extends State<TrustPage> {
  TrustView? _view;
  String? _note;
  bool _busy = false;

  @override
  void initState() {
    super.initState();
    widget.source.load().then((v) => mounted ? setState(() => _view = v) : null);
  }

  Future<void> _set(String kind, {required bool open, String? text}) async {
    setState(() {
      _busy = true;
      _note = null;
    });
    try {
      final v = await widget.source.set(kind, open: open, text: text);
      if (mounted) setState(() => _view = v.failed == null ? v : _view);
      if (v.failed != null && mounted) setState(() => _note = '没有成功：${v.failed}');
    } catch (e) {
      if (mounted) setState(() => _note = '没有成功：${e is StateError ? e.message : e}');
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  String _label(String kind, {String? text}) {
    for (final (k, l) in trustBuiltin) {
      if (k == kind) return l;
    }
    if (kind.startsWith('lit:')) return '这一条命令：${text ?? kind}';
    return kind;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final muted = TextStyle(color: t.muted);
    final v = _view;
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(
          backgroundColor: t.bg, foregroundColor: t.text, title: Text('放行 · ${widget.source.deviceName}', style: TextStyle(color: t.text))),
      body: ListView(key: const Key('trust-page'), padding: const EdgeInsets.all(16), children: [
        Text(trustNote, style: muted),
        const SizedBox(height: 12),
        if (v == null)
          Text('正在读取…', style: muted)
        else if (v.unsupported)
          Text('这台设备的 rApp 版本太旧，没有放行', style: muted)
        else if (v.failed != null)
          Text('读不到：${v.failed}', style: muted)
        else ...[
          if (v.why != null) Text(v.why!, style: TextStyle(color: t.warn)),
          if (_note != null) Text(_note!, key: const Key('trust-note'), style: TextStyle(color: t.warn)),
          _heading('内置的 4 类', t),
          for (final (k, l) in trustBuiltin)
            SwitchListTile(
              key: Key('trust-builtin-$k'),
              title: Text(l, style: TextStyle(color: t.text)),
              value: v.has(k),
              onChanged: _busy ? null : (on) => _set(k, open: on),
            ),
          _heading('已放开的', t),
          if (v.open.where((o) => !trustBuiltin.any((b) => b.$1 == o.kind)).isEmpty) Text('没有别的', style: muted),
          for (final o in v.open.where((o) => !trustBuiltin.any((b) => b.$1 == o.kind)))
            ListTile(
              key: Key('trust-open-${o.kind}'),
              title: Text(_label(o.kind, text: o.text), style: TextStyle(color: t.text)),
              trailing: TextButton(onPressed: _busy ? null : () => _set(o.kind, open: false), child: const Text('收回')),
            ),
          _heading('最近的记录', t),
          if (v.recent.isEmpty) Text('最近 7 天没有记录', style: muted),
          for (final (i, l) in v.recent.indexed) _line(i, l, v, t),
        ],
      ]),
    );
  }

  Widget _heading(String text, RappTokens t) => Padding(
        padding: const EdgeInsets.only(top: 16, bottom: 4),
        child: Text(text, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
      );

  static String _when(int ms) {
    final d = DateTime.fromMillisecondsSinceEpoch(ms);
    String two(int n) => n.toString().padLeft(2, '0');
    return '${d.month}月${d.day}日 ${two(d.hour)}:${two(d.minute)}';
  }

  static const _decisions = {
    'open': '已放开，直接做了',
    'allowed_once': '允许了这一次',
    'denied': '拒绝了',
    'void': '作废',
    'expired': '过期',
    'refused': '没让终端答',
    'answered': '人答了确认框',
    'opened': '放开',
    'closed': '收回',
  };

  Widget _line(int i, AuditLine l, TrustView v, RappTokens t) {
    final style = Theme.of(context).textTheme.bodySmall ?? const TextStyle(fontSize: 12);
    final who = l.who == 'person' ? '你' : (l.caller ?? '一个终端');
    final where = l.target == null ? '' : ' → ${l.target}';
    final kind = l.never != null ? '永远要问' : l.kinds.map((k) => k.startsWith('lit:') ? '认不出的命令' : _label(k)).join('、');
    // A literal kind is its line; one with none (a question that says nothing of itself) is every such one: not opened.
    final openable = l.never == null && l.via != 'trust'
        ? l.kinds.where((k) => !v.has(k) && (!k.startsWith('lit:') || (l.text?.trim().isNotEmpty ?? false))).toList()
        : const <String>[];
    return Container(
      key: Key('trust-line-$i'),
      padding: const EdgeInsets.symmetric(vertical: 6),
      decoration: BoxDecoration(border: Border(bottom: BorderSide(color: t.line))),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text('${_when(l.ts)}  $who$where  ${_decisions[l.decision] ?? l.decision}', style: style.copyWith(color: t.text)),
        if (l.text != null) Text(l.text!, maxLines: 3, overflow: TextOverflow.ellipsis, style: t.monoOf(style.copyWith(color: t.text))),
        if (kind.isNotEmpty) Text(kind, style: style.copyWith(color: t.muted)),
        if (l.said != null) Text('你说：${l.said}', style: style.copyWith(color: t.muted)),
        for (final k in openable)
          Align(
            alignment: Alignment.centerLeft,
            child: TextButton(
              key: Key('trust-open-from-$i-$k'),
              onPressed: _busy ? null : () => _set(k, open: true, text: k.startsWith('lit:') ? l.text : null),
              child: Text(openable.length == 1 ? '放开这一类' : '放开 ${k.startsWith('lit:') ? '这一条' : k}'),
            ),
          ),
      ]),
    );
  }
}
