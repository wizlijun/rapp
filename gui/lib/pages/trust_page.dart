// 全局设置 → 放行 (exec-permission spec §4.3, §4.9): what a device's Host may do without asking. Above, the kinds that are
// open (each can be closed) and the 4 classes (each can be opened); below, the latest records, each with
// 「放开这一类」. What is always asked has no button anywhere. On the phone 设置 → 放行 lists the devices first.
import 'dart:async';

import 'package:flutter/material.dart';

import '../hub_client.dart' show HubHost;
import '../human_press.dart';
import '../trust_model.dart';
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import '../ui/alert_marks.dart';
import '../ui/popup_motion.dart';

const trustNote = '放开的种类只对这台的 Host 生效，别的终端照样要问你。追不回的删改、花钱、以你的名义对外、改安全设置本身，这 4 类永远要问，放不开。';

/// [deviceNameOf]: a device's name by its id, null when it is not known (an app let through names the device it is on).
Future<void> openTrustPage(BuildContext context, TrustSource source, {String? Function(String id)? deviceNameOf}) =>
    Navigator.of(context)
        .push(MaterialPageRoute<void>(builder: (_) => TrustPage(source: source, deviceNameOf: deviceNameOf)));

/// The apps `rapp app` knows, by id, as a person calls them.
const _appNames = {'claude-desktop': 'Claude', 'antigravity-app': 'Antigravity', 'grok-bot': 'Grok Bot'};

/// An app let through for the Host (`app:<device id>/<app id>`) in words; null for any other kind. An app or a device
/// not known here is called by its id.
String? trustAppLabel(String kind, String? Function(String id)? deviceNameOf) {
  if (!kind.startsWith('app:')) return null;
  final rest = kind.substring(4);
  final slash = rest.indexOf('/');
  if (slash <= 0 || slash == rest.length - 1) return null;
  final device = rest.substring(0, slash), app = rest.substring(slash + 1);
  return '让 Host 用 ${deviceNameOf?.call(device) ?? device} 上的 ${_appNames[app] ?? app}';
}

/// This machine's page; null when this app has no service of its own here.
TrustSource? localTrustSource(MainState state) {
  final id = state.localLoadId;
  if (id == null) return null;
  return LocalTrustSource(state.data.localDir,
      deviceName: '本机', deviceId: id, hostName: () => hostComponentName(state.monitor?.components));
}

Future<void> openTrustDevicesPage(BuildContext context, MainState state) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => TrustDevicesPage(state: state)));

/// The devices to open a page of: this machine (when it has a service) and every device the hub knows.
List<(String, TrustSource)> trustSources(MainState state) {
  final hub = state.hub;
  return [
    if (localTrustSource(state) case final s?) ('本机', s),
    if (hub != null)
      for (final HubHost h in hub.hosts)
        if (h.id != state.localLoadId) (state.deviceName(h.id), HubTrustSource(hub, h.id, deviceName: state.deviceName(h.id))),
  ];
}

/// How many kinds the devices propose to hand to the Host, summed; a device that cannot be asked, is too old, or has
/// not answered when [giveUp] completes, counts 0.
Future<int> trustProposalCount(Iterable<TrustSource> sources, {Future<void>? giveUp}) async {
  final late = giveUp?.then((_) => const TrustView(failed: 'no answer'));
  final counts = await Future.wait([
    for (final s in sources)
      () async {
        try {
          final v = await (late == null ? s.load() : Future.any([s.load(), late]));
          final seen = v.seen;
          if (v.unsupported || v.failed != null || seen == null) return 0;
          return trustProposals(seen, v.open, n: proposeAfter, hostName: v.hostName).length;
        } catch (_) {
          return 0;
        }
      }(),
  ]);
  return counts.fold<int>(0, (a, b) => a + b);
}

/// 设置 → 放行 on the phone: the count of proposals, fetched once when it opens.
class TrustSettingsRow extends StatefulWidget {
  const TrustSettingsRow({super.key, required this.sources, required this.onTap, this.style});
  final List<TrustSource> sources;
  final VoidCallback onTap;
  final TextStyle? style;

  @override
  State<TrustSettingsRow> createState() => _TrustSettingsRowState();
}

/// How long a device is waited for.
const _trustCountWait = Duration(seconds: 5);

class _TrustSettingsRowState extends State<TrustSettingsRow> {
  int _n = 0;
  final _giveUp = Completer<void>();
  late final Timer _wait;

  @override
  void initState() {
    super.initState();
    _wait = Timer(_trustCountWait, _giveUp.complete);
    trustProposalCount(widget.sources, giveUp: _giveUp.future).then((n) => mounted ? setState(() => _n = n) : null);
  }

  @override
  void dispose() {
    _wait.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return InkWell(
      key: const Key('trust-settings'),
      onTap: widget.onTap,
      child: Container(
        constraints: const BoxConstraints(minHeight: 56),
        alignment: Alignment.centerLeft,
        child: Row(children: [
          Expanded(child: Text('放行', style: widget.style?.copyWith(color: t.text))),
          if (_n > 0) Text('$_n', key: const Key('trust-settings-count'), style: widget.style?.copyWith(color: t.warn)),
          const SizedBox(width: 4),
          Icon(Icons.chevron_right, size: 18, color: t.muted),
        ]),
      ),
    );
  }
}

/// The devices to open a page of: this machine (when it has a service) and every device this app knows.
class TrustDevicesPage extends StatelessWidget {
  const TrustDevicesPage({super.key, required this.state});
  final MainState state;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final rows = trustSources(state);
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
            onTap: () => openTrustPage(context, s, deviceNameOf: state.knownName),
          ),
        const SizedBox(height: 16),
        Text(trustNote, style: TextStyle(color: t.muted)),
      ]),
    );
  }
}

class TrustPage extends StatefulWidget {
  const TrustPage({super.key, required this.source, this.deviceNameOf});
  final TrustSource source;

  /// A device's name by its id; null when it is not known.
  final String? Function(String id)? deviceNameOf;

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

  /// Opening a kind takes a person's press (SF-261213-08); closing one never waits for that.
  Future<void> _set(String kind, {required bool open, String? text}) async {
    if (open && !await HumanPress.check()) {
      if (mounted) setState(() => _note = humanPressText);
      return;
    }
    await _run(() => widget.source.set(kind, open: open, text: text));
  }

  /// Runs one change; when it throws (a regret can stop half way) the page is read again, not left stale.
  Future<void> _run(Future<TrustView> Function() change) async {
    setState(() {
      _busy = true;
      _note = null;
    });
    try {
      final v = await change();
      if (mounted) setState(() => _view = v.failed == null ? v : _view);
      if (v.failed != null && mounted) setState(() => _note = '没有成功：${v.failed}');
    } catch (e) {
      final msg = '没有成功：${e is StateError ? e.message : e}';
      TrustView? fresh;
      try {
        fresh = await widget.source.load();
      } catch (_) {}
      if (mounted) {
        setState(() {
          _note = msg;
          if (fresh != null && fresh.failed == null) _view = fresh;
        });
      }
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// 「这次不该放」 asks first; what it closes, of what is open now, is said in words (spec §5.3).
  Future<void> _regret(AuditLine l, TrustView v) async {
    final closes = regretCloses(l).where(v.has).toList();
    final others = [for (final k in closes) if (k != 'read-only') _label(k, text: l.text)].join('、');
    final String text;
    if (closes.isEmpty) {
      text = '这一次放过去的不会收回，只是把这类命令的次数清零。';
    } else if (closes.contains('read-only')) {
      text = '会关掉 只看不改的命令，里面的命令都回到要你点${others.isEmpty ? '' : '；还收回 $others'}';
    } else {
      text = '收回 $others，次数清零？';
    }
    final ok = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        key: const Key('trust-regret-dialog'),
        content: Text(text),
        actions: [
          TextButton(onPressed: () => Navigator.pop(c, false), child: const Text('取消')),
          TextButton(key: const Key('trust-regret-confirm'), onPressed: () => Navigator.pop(c, true), child: const Text('确定')),
        ],
      ),
    );
    if (ok == true && mounted) await _run(() => widget.source.regret(l));
  }

  String _label(String kind, {String? text}) {
    for (final (k, l) in trustBuiltin) {
      if (k == kind) return l;
    }
    if (kind.startsWith('lit:')) return '这一条命令：${text ?? kind}';
    return trustAppLabel(kind, widget.deviceNameOf) ?? kind;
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
          if (v.why != null) alertText(context, v.why!),
          if (_note != null) alertText(context, _note!, key: const Key('trust-note')),
          _heading('内置的 4 类', t),
          for (final (k, l) in trustBuiltin)
            HumanPressTarget(
              child: SwitchListTile(
                key: Key('trust-builtin-$k'),
                title: Text(l, style: TextStyle(color: t.text)),
                value: v.has(k),
                onChanged: _busy ? null : (on) => _set(k, open: on),
              ),
            ),
          if (v.canMark) ..._proposals(v, t),
          _heading('已放开的', t),
          if (v.open.where((o) => !trustBuiltin.any((b) => b.$1 == o.kind)).isEmpty) Text('没有别的', style: muted),
          for (final o in v.open.where((o) => !trustBuiltin.any((b) => b.$1 == o.kind)))
            ListTile(
              key: Key('trust-open-${o.kind}'),
              title: Text(_label(o.kind, text: o.text), style: TextStyle(color: t.text)),
              subtitle: o.device == trustDefaultDevice ? Text('rApp 默认放开', style: muted) : null,
              trailing: TextButton(onPressed: _busy ? null : () => _set(o.kind, open: false), child: const Text('收回')),
            ),
          _heading('最近的记录', t),
          if (v.recent.isEmpty) Text('最近 7 天没有记录', style: muted),
          for (final (i, l) in v.recent.indexed) _line(i, l, v, t),
        ],
      ]),
    );
  }

  List<Widget> _proposals(TrustView v, RappTokens t) {
    final ps = trustProposals(v.seen!, v.open, n: proposeAfter, hostName: v.hostName);
    if (ps.isEmpty) return const [];
    return [
      _heading('可以交给 Host 的', t),
      for (final p in ps)
        ListTile(
          key: Key('trust-proposal-${p.kind}'),
          title: Text(_label(p.kind, text: p.text), style: TextStyle(color: t.text)),
          subtitle: Text('你放行过 ${p.count} 次，没拒绝过', style: TextStyle(color: t.muted)),
          trailing: Row(mainAxisSize: MainAxisSize.min, children: [
            TextButton(
                key: Key('trust-proposal-no-${p.kind}'),
                onPressed: _busy ? null : () => _run(() => widget.source.decline(p.kind, text: p.text)),
                child: const Text('不用')),
            HumanPressTarget(
              child: TextButton(
                  key: Key('trust-proposal-give-${p.kind}'),
                  onPressed: _busy ? null : () => _set(p.kind, open: true, text: p.text),
                  child: const Text('交给 Host')),
            ),
          ]),
        ),
    ];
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
    final regretted = [...?v.seen, ...v.recent].any((x) => x.decision == 'regretted' && x.of == l.ts);
    return Container(
      key: Key('trust-line-$i'),
      padding: const EdgeInsets.symmetric(vertical: 6),
      decoration: BoxDecoration(border: Border(bottom: t.side(t.line))),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text('${_when(l.ts)}  $who$where  ${_decisions[l.decision] ?? l.decision}', style: style.copyWith(color: t.text)),
        if (l.text != null) Text(l.text!, maxLines: 3, overflow: TextOverflow.ellipsis, style: t.monoOf(style.copyWith(color: t.text))),
        if (kind.isNotEmpty) Text(kind, style: style.copyWith(color: t.muted)),
        if (l.said != null) Text('你说：${l.said}', style: style.copyWith(color: t.muted)),
        if (v.canMark && (l.decision == 'open' || l.decision == 'allowed_once'))
          if (regretted)
            Text('已标不该放', key: Key('trust-regretted-$i'), style: style.copyWith(color: t.muted))
          else
            Align(
              alignment: Alignment.centerLeft,
              child: TextButton(key: Key('trust-regret-$i'), onPressed: _busy ? null : () => _regret(l, v), child: const Text('这次不该放')),
            ),
        for (final k in openable)
          Align(
            alignment: Alignment.centerLeft,
            child: HumanPressTarget(
                child: TextButton(
              key: Key('trust-open-from-$i-$k'),
              onPressed: _busy ? null : () => _set(k, open: true, text: k.startsWith('lit:') ? l.text : null),
              child: Text(openable.length == 1 ? '放开这一类' : '放开 ${k.startsWith('lit:') ? '这一条' : k}'),
            )),
          ),
      ]),
    );
  }
}
