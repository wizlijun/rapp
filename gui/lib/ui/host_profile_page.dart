import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';

import '../host_profile_model.dart';
import 'host_avatar.dart';
import 'tokens.dart';

/// 「档案」: the Host's picture, name, first day and version, its numbers today, this period and all along, and its last
/// 14 days (spec 2026-12-10-rapp-host-profile-p1 §4.8). Only to look at; asks for the profile once on opening.
class HostProfilePage extends StatefulWidget {
  const HostProfilePage(this.deviceId, {super.key});
  final String deviceId;

  @override
  State<HostProfilePage> createState() => _HostProfilePageState();
}

class _HostProfilePageState extends State<HostProfilePage> {
  bool _asked = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_asked) return;
    _asked = true;
    final profiles = HostProfilesScope.maybeOf(context);
    if (profiles != null) unawaited(profiles.load(widget.deviceId));
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final profiles = HostProfilesScope.maybeOf(context);
    final p = profiles?.profileOf(widget.deviceId);
    final problem = profiles == null ? '没取到档案' : profiles.problemOf(widget.deviceId);
    return Scaffold(
      appBar: AppBar(title: const Text('档案')),
      body: p == null
          ? Center(
              child: problem == null
                  ? const CircularProgressIndicator()
                  : Padding(
                      padding: const EdgeInsets.all(24),
                      child: Text(problem, textAlign: TextAlign.center, style: TextStyle(color: t.muted)),
                    ),
            )
          : _ProfileView(profile: p, deviceId: widget.deviceId, avatar: profiles?.avatarOf(widget.deviceId), problem: problem),
    );
  }
}

class _ProfileView extends StatelessWidget {
  const _ProfileView({required this.profile, required this.deviceId, this.avatar, this.problem});
  final String deviceId;
  final HostProfile profile;
  final Uint8List? avatar;

  /// The last ask failed: the numbers are the ones from before.
  final String? problem;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final text = Theme.of(context).textTheme;
    final muted = (text.bodyMedium ?? const TextStyle()).copyWith(color: t.muted);
    final p = profile;
    final v = p.version;
    final since = p.since;
    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        Row(children: [
          HostAvatar(name: p.name, id: deviceId, bytes: avatar, size: 56),
          const SizedBox(width: 12),
          Expanded(child: Text(p.name, style: text.titleLarge?.copyWith(color: t.text))),
        ]),
        const SizedBox(height: 8),
        Text(since == null ? '入职日没写' : '入职 $since · 第 ${p.day} 天', style: muted),
        if (v != null) Text('第 ${v.n} 版 · ${v.since} 起${v.note == null ? '' : '：${v.note}'}', style: muted),
        if (p.avatarProblem case final a?) Text('头像没换上：$a', style: muted),
        if (problem case final w?) Text(w, style: muted),
        const SizedBox(height: 12),
        if (!p.ledger) Text('还没有日账', style: muted) else ..._numbers(context, p, muted),
      ],
    );
  }

  List<Widget> _numbers(BuildContext context, HostProfile p, TextStyle muted) {
    final t = RappTokens.of(context);
    final text = Theme.of(context).textTheme;
    // Numbers line up (tabular figures); 「—」, nothing counted, is in the secondary colour, unlike 0.
    final cellStyle = (text.bodyMedium ?? const TextStyle()).copyWith(color: t.text, fontFeatures: const [FontFeature.tabularFigures()]);
    final dashStyle = cellStyle.copyWith(color: t.muted);
    final cols = [('今天', p.today), if (p.period case final x?) ('这一期', x), if (p.total case final x?) ('累计', x)];
    Widget cell(String s, {TextStyle? style, bool right = true}) => Padding(
          padding: const EdgeInsets.symmetric(vertical: 3, horizontal: 4),
          child: Text(s, textAlign: right ? TextAlign.right : TextAlign.left, style: style ?? (s == '—' ? dashStyle : cellStyle)),
        );
    final at = DateTime.fromMillisecondsSinceEpoch(p.at * 1000);
    String two(int n) => n.toString().padLeft(2, '0');
    return [
      Table(
        columnWidths: const {0: IntrinsicColumnWidth()},
        defaultColumnWidth: const FlexColumnWidth(),
        defaultVerticalAlignment: TableCellVerticalAlignment.middle,
        children: [
          TableRow(children: [cell('', right: false), for (final (name, _) in cols) cell(name, style: muted)]),
          for (final row in hostProfileRows)
            TableRow(children: [
              cell(row, style: muted, right: false),
              for (final (i, (_, tense)) in cols.indexed) cell(hostCell(row, tense, today: i == 0)),
            ]),
        ],
      ),
      const SizedBox(height: 8),
      Text('数算到 ${two(at.hour)}:${two(at.minute)}。工资是这台设备订阅的全部月费，没有按 Host 和你拆。', style: muted),
      if (p.recent.isNotEmpty) ...[
        const SizedBox(height: 16),
        Text('最近 14 天', style: text.titleSmall?.copyWith(color: t.text)),
        const SizedBox(height: 4),
        Table(
          defaultColumnWidth: const FlexColumnWidth(),
          defaultVerticalAlignment: TableCellVerticalAlignment.middle,
          children: [
            TableRow(children: [
              cell('日期', style: muted, right: false),
              cell('在岗', style: muted),
              cell('工时', style: muted),
              cell('工作量', style: muted),
            ]),
            for (final d in p.recent)
              TableRow(children: [
                cell(d.date.length == 10 ? d.date.substring(5) : d.date, right: false),
                cell(hostPct(d.upPct)),
                cell(hostHours(d.workMin)),
                cell(hostUsd(d.usd)),
              ]),
          ],
        ),
      ],
    ];
  }
}
