// 能力目录页 (who-directory spec §7.6): what each Host takes on and the services on its device, as the center service
// has them. Read-only: nothing to edit, delete or approve. `how` and `start` are for the Host that runs a service and
// are not shown. With no service, or one that cannot be reached, it says so and shows nothing from before.
import 'package:flutter/material.dart';

import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/words.dart';
import '../name_line.dart';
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
String _where(Object? runsIn, UiML10n w) {
  if (runsIn is! Map || runsIn.isEmpty) return '';
  final e = runsIn.entries.first;
  final v = _str(e.value);
  if (v.isEmpty) return '';
  return switch (e.key) {
    'term' => w.whoRunsInTerm(v),
    'app' => w.whoRunsInApp(v),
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
        appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text(context.uiMWords.whoTitle, style: TextStyle(color: t.text))),
        body: _body(context, t),
      ),
    );
  }

  Widget _body(BuildContext context, RappTokens t) {
    Widget say(String words) => Padding(
          padding: const EdgeInsets.all(16),
          child: Text(words, key: const Key('who-note'), style: TextStyle(color: t.muted)),
        );
    final w = context.uiMWords;
    if (!dir.supported) return say(w.whoCenterTooOld);
    final all = dir.all;
    if (dir.noCenter) return say(w.whoNoCenter);
    if (!dir.reachable) return say(w.whoCenterUnreachable);
    if (all == null) return say(w.whoLoading);
    final groups = _groups(all);
    final seen = all['seen'] is Map ? all['seen'] as Map : const {};
    final at = dir.at;
    return ListView(key: const Key('who-list'), padding: const EdgeInsets.all(16), children: [
      if (at != null)
        Text(w.whoAsOf(_mdhm(at)), style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
      if (groups.isEmpty)
        Padding(
          padding: const EdgeInsets.only(top: 12),
          child: Text(w.whoEmpty, style: TextStyle(color: t.muted)),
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
    final w = context.uiMWords;
    final h = g.host;
    // On one line ([oneLineName]): an entry written before names were cleaned can have a line break in them.
    final written = oneLineName(_str(h?['device_name']));
    final deviceName = written.isNotEmpty ? written : oneLineName(nameOf?.call(device) ?? '');
    final names = [if (h != null) oneLineName(_str(h['name'])), deviceName].where((n) => n.isNotEmpty).toList();
    final title = names.isEmpty ? w.whoDeviceTitle(device) : '${names.join(' · ')} ($device)';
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
        if (h == null) line(w.whoNoHost),
        if (h != null) ...[
          if (_str(h['scope']).isNotEmpty) line(w.whoScope(_str(h['scope']))),
          if (_str(h['note']).isNotEmpty) line(w.whoNote(_str(h['note']))),
          if (duties.isEmpty) line(w.whoDutiesNone) else ...[
            line(w.whoDuties),
            for (final d in duties) Padding(padding: const EdgeInsets.only(left: 16, top: 2), child: Text('· $d', style: body)),
          ],
        ],
        if (g.services.isEmpty)
          line(w.whoServicesNone)
        else ...[
          line(w.whoServices),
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

  (Lamp, String) _state(UiML10n w) {
    final s = widget.seen;
    final state = s is Map ? s['state'] : null;
    final at = s is Map && s['at'] is int ? DateTime.fromMillisecondsSinceEpoch(s['at'] as int) : null;
    final (lamp, word) = switch (state) {
      'up' => (Lamp.active, w.whoUp),
      'down' => (Lamp.disconnected, w.whoDown),
      _ => (Lamp.offline, ''),
    };
    if (word.isEmpty || at == null) return (Lamp.offline, w.whoNeverChecked);
    final age = widget.now.difference(at);
    if (age > _stale) {
      final hours = age.inHours;
      return (lamp, hours < 48 ? w.whoUncheckedHours(word, hours) : w.whoUncheckedDays(word, hours ~/ 24));
    }
    final today = at.year == widget.now.year && at.month == widget.now.month && at.day == widget.now.day;
    return (lamp, w.whoCheckedAt(word, today ? _hm(at) : _mdhm(at)));
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final w = context.uiMWords;
    final r = widget.rec;
    final (lamp, state) = _state(w);
    final ports = [
      if (r['ports'] is List)
        for (final p in r['ports'] as List)
          if (p is int) ':$p',
    ].join(' ');
    final title = _str(r['title']).isNotEmpty ? _str(r['title']) : _str(r['name']);
    final rest = [_where(r['runs_in'], w), ports].where((s) => s.isNotEmpty).join('  ');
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
                if (_str(r['does']).isNotEmpty) detail(w.whoDoes(_str(r['does']))),
                if (_str(r['input']).isNotEmpty) detail(w.whoInput(_str(r['input']))),
                if (_str(r['output']).isNotEmpty) detail(w.whoOutput(_str(r['output']))),
                if (r['ask_owner'] == true) detail(w.whoAsksOwner),
              ],
            ]),
          ),
        ]),
      ),
    );
  }
}
