// 能力目录页 (who-directory spec §7.6): what each Host takes on and the services on its device, as the center service
// has them. Read-only: nothing to edit, delete or approve. `how` and `start` are for the Host that runs a service and
// are not shown. With no service, or one that cannot be reached, it says so and shows nothing from before.
import 'package:flutter/material.dart';

import '../state/who_dir.dart';
import 'lamp.dart';
import 'tokens.dart';

/// Opens the directory page over [context]'s navigator.
Future<void> openWhoPage(BuildContext context, WhoDir dir, {String Function(String id)? nameOf}) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => WhoPage(dir: dir, nameOf: nameOf)));

/// Past this the state is said with how long it has gone unchecked (spec §6.3).
const _stale = Duration(hours: 2);

String _two(int n) => n.toString().padLeft(2, '0');
String _hm(DateTime t) => '${_two(t.hour)}:${_two(t.minute)}';
String _mdhm(DateTime t) => '${_two(t.month)}-${_two(t.day)} ${_hm(t)}';

String _str(Object? v) => v is String ? v.trim() : '';

/// Where a service runs: 终端「…」, app「…」 or the words given.
String _where(Object? runsIn) {
  if (runsIn is! Map || runsIn.isEmpty) return '';
  final e = runsIn.entries.first;
  final v = _str(e.value);
  if (v.isEmpty) return '';
  return switch (e.key) {
    'term' => '终端「$v」',
    'app' => 'app「$v」',
    _ => v,
  };
}

/// One device's part of the table.
class _Group {
  Map<String, Object?>? host;
  final services = <String, Map<String, Object?>>{};
}

class WhoPage extends StatelessWidget {
  const WhoPage({super.key, required this.dir, this.nameOf, this.now = DateTime.now});
  final WhoDir dir;

  /// A device's name by its id, for a Host entry without one and a device with no Host entry.
  final String Function(String id)? nameOf;
  final DateTime Function() now;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return ListenableBuilder(
      listenable: dir,
      builder: (context, _) => Scaffold(
        backgroundColor: t.bg,
        appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text('能力目录', style: TextStyle(color: t.text))),
        body: _body(context, t),
      ),
    );
  }

  Widget _body(BuildContext context, RappTokens t) {
    Widget say(String words) => Padding(
          padding: const EdgeInsets.all(16),
          child: Text(words, key: const Key('who-note'), style: TextStyle(color: t.muted)),
        );
    if (!dir.supported) return say('中心服务的版本还没有能力目录，要先升级中心服务那台');
    final all = dir.all;
    if (dir.noCenter) return say('没有在用中心服务');
    if (!dir.reachable) return say('中心服务连不上');
    if (all == null) return say('正在读目录…');
    final groups = _groups(all);
    final seen = all['seen'] is Map ? all['seen'] as Map : const {};
    final at = dir.at;
    return ListView(key: const Key('who-list'), padding: const EdgeInsets.all(16), children: [
      if (at != null)
        Text('目录 ${_mdhm(at)} 的样子', style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
      if (groups.isEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 12),
          child: Text('目录是空的，还没有 Host 写过', style: TextStyle(color: t.muted)),
        ),
      for (final e in groups.entries) _group(context, t, e.key, e.value, seen),
    ]);
  }

  /// By device id, then each service by its id (as `rapp who ls` has them).
  static Map<String, _Group> _groups(Map<String, Object?> all) {
    final out = <String, _Group>{};
    final entries = all['entries'];
    if (entries is! Map) return out;
    final ids = entries.keys.whereType<String>().toList()..sort();
    for (final id in ids) {
      final e = entries[id];
      final rec = e is Map && e['rec'] is Map ? (e['rec'] as Map).cast<String, Object?>() : null;
      if (rec == null) continue;
      final parts = id.split(':');
      if (parts[0] == 'host' && parts.length == 2) {
        out.putIfAbsent(parts[1], _Group.new).host = rec;
      } else if (parts[0] == 'svc' && parts.length == 3) {
        out.putIfAbsent(parts[1], _Group.new).services[id] = rec;
      }
    }
    return Map.fromEntries(out.entries.toList()..sort((a, b) => a.key.compareTo(b.key)));
  }

  Widget _group(BuildContext context, RappTokens t, String device, _Group g, Map seen) {
    final body = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text);
    final head = Theme.of(context).textTheme.titleSmall?.copyWith(color: t.text);
    final h = g.host;
    final deviceName = _str(h?['device_name']).isNotEmpty ? _str(h?['device_name']) : (nameOf?.call(device) ?? '');
    final names = [if (h != null) _str(h['name']), deviceName].where((n) => n.isNotEmpty).toList();
    final title = names.isEmpty ? '设备 $device' : '${names.join(' · ')} ($device)';
    final duties = [
      if (h?['duties'] is List)
        for (final d in h!['duties'] as List)
          if (d is Map && _str(d['text']).isNotEmpty) _str(d['text']),
    ];
    Widget line(String s, {double top = 4}) => Padding(padding: EdgeInsets.only(top: top), child: Text(s, style: body));
    return Container(
      key: Key('who-group-$device'),
      padding: const EdgeInsets.symmetric(vertical: 12),
      decoration: BoxDecoration(border: Border(bottom: BorderSide(color: t.line))),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(title, style: head),
        if (h == null) line('这台没有 Host'),
        if (h != null) ...[
          if (_str(h['scope']).isNotEmpty) line('范围：${_str(h['scope'])}'),
          if (_str(h['note']).isNotEmpty) line('备注：${_str(h['note'])}'),
          if (duties.isEmpty) line('职责：还没有') else ...[
            line('职责：'),
            for (final d in duties) Padding(padding: const EdgeInsets.only(left: 16, top: 2), child: Text('· $d', style: body)),
          ],
        ],
        if (g.services.isEmpty)
          line('服务：还没有')
        else ...[
          line('服务：'),
          for (final e in g.services.entries)
            _ServiceRow(key: Key('who-svc-${e.key}'), rec: e.value, seen: seen[e.key], now: now()),
        ],
      ]),
    );
  }
}

/// One service: its lamp, title, where it runs, its ports and how it stands; a tap shows what it does, what to give it,
/// what it gives back and whether the owner is asked each time.
class _ServiceRow extends StatefulWidget {
  const _ServiceRow({super.key, required this.rec, required this.seen, required this.now});
  final Map<String, Object?> rec;
  final Object? seen;
  final DateTime now;

  @override
  State<_ServiceRow> createState() => _ServiceRowState();
}

class _ServiceRowState extends State<_ServiceRow> {
  bool _open = false;

  (Lamp, String) _state() {
    final s = widget.seen;
    final state = s is Map ? s['state'] : null;
    final at = s is Map && s['at'] is int ? DateTime.fromMillisecondsSinceEpoch(s['at'] as int) : null;
    final (lamp, word) = switch (state) {
      'up' => (Lamp.active, '在跑'),
      'down' => (Lamp.disconnected, '停了'),
      _ => (Lamp.offline, ''),
    };
    if (word.isEmpty || at == null) return (Lamp.offline, '没核对过');
    final age = widget.now.difference(at);
    if (age > _stale) {
      final hours = age.inHours;
      return (lamp, '$word · ${hours < 48 ? '$hours 小时' : '${hours ~/ 24} 天'}没核对了');
    }
    final today = at.year == widget.now.year && at.month == widget.now.month && at.day == widget.now.day;
    return (lamp, '$word · ${today ? _hm(at) : _mdhm(at)} 核对');
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final r = widget.rec;
    final (lamp, state) = _state();
    final ports = [
      if (r['ports'] is List)
        for (final p in r['ports'] as List)
          if (p is int) ':$p',
    ].join(' ');
    final title = _str(r['title']).isNotEmpty ? _str(r['title']) : _str(r['name']);
    final rest = [_where(r['runs_in']), ports].where((s) => s.isNotEmpty).join('  ');
    // One line of the text, so the lamp sits centred on the first line.
    final lineH = (style?.fontSize ?? 14) * (style?.height ?? 1.4) * MediaQuery.textScalerOf(context).scale(1);
    Widget detail(String s) => Padding(padding: const EdgeInsets.only(top: 2), child: Text(s, style: style?.copyWith(color: t.text)));
    return InkWell(
      onTap: () => setState(() => _open = !_open),
      child: Padding(
        padding: const EdgeInsets.only(left: 16, top: 6, bottom: 6),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          SizedBox(height: lineH, child: Center(child: StatusLamp(lamp))),
          const SizedBox(width: 8),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text.rich(
                TextSpan(children: [
                  TextSpan(text: title, style: TextStyle(color: t.text)),
                  if (rest.isNotEmpty) TextSpan(text: '  $rest', style: TextStyle(color: t.muted)),
                  TextSpan(
                    text: '  $state',
                    style: TextStyle(color: lamp == Lamp.disconnected ? t.attention : t.muted),
                  ),
                ]),
                style: style,
                softWrap: true,
              ),
              if (_open) ...[
                if (_str(r['does']).isNotEmpty) detail('能做：${_str(r['does'])}'),
                if (_str(r['input']).isNotEmpty) detail('要给它：${_str(r['input'])}'),
                if (_str(r['output']).isNotEmpty) detail('交回：${_str(r['output'])}'),
                if (r['ask_owner'] == true) detail('每次都先问你'),
              ],
            ]),
          ),
        ]),
      ),
    );
  }
}
