// 全局设置 → 安全巡检 (security patrol spec §5.2, §6.3–§6.5): 定时巡检 on this computer, 现在查一次, the daily line, what
// was not checked, and the findings, newest trouble first; below, 历史 (90 days) and 我说过正常的. A phone has the same page
// without the switch. Names, IPs and titles are shown as plain text, as they came.
import 'package:flutter/material.dart';

import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../ui/alert_marks.dart';
import '../ui/popup_motion.dart';
import '../ui/tokens.dart';
import 'sec_detail.dart';
import 'sec_model.dart';
import 'sec_source.dart';

Future<void> openSecPage(BuildContext context, SecSource source) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => SecPage(source: source)));

/// A level in the app's language.
String secLevelWord(String level, PagesL10n w) => switch (level) {
      secHigh => w.secLevelHigh,
      secMedium => w.secLevelMedium,
      secLow => w.secLevelLow,
      _ => level,
    };

/// 高 red, 中 orange, 低 grey: the theme's own warning colours.
Color secLevelColor(String level, RappTokens t) => switch (level) {
      secHigh => t.danger,
      secMedium => t.warn,
      _ => t.muted,
    };

/// A finding's state in the app's language.
String secStateWord(String state, PagesL10n w) => switch (state) {
      secNew => w.secStateNew,
      secSeen => w.secStateSeen,
      secNormal => w.secStateNormal,
      secDone => w.secStateDone,
      _ => state,
    };

String _two(int n) => n.toString().padLeft(2, '0');

/// A local time as a record shows one (month, day, hour and minute).
String secWhen(DateTime d, PagesL10n w) => w.trustWhen(d.month, d.day, '${_two(d.hour)}:${_two(d.minute)}');

/// A local date, `2027-03-30`.
String secDate(DateTime d) => '${d.year}-${_two(d.month)}-${_two(d.day)}';

/// The daily line (spec §6.3): yesterday's numbers only; null before the first day is counted.
String? secDailyLine(SecStatus s, PagesL10n w) => switch (s.yesterday) {
      null => null,
      final y => s.learning ? w.secDailyLearning(y.high, y.medium, y.low) : w.secDaily(y.high, y.medium, y.low),
    };

class SecPage extends StatefulWidget {
  const SecPage({super.key, required this.source});
  final SecSource source;

  @override
  State<SecPage> createState() => _SecPageState();
}

class _SecPageState extends State<SecPage> {
  SecList? _list;
  String? _failed, _note;
  List<SecFinding>? _history;
  bool _scanning = false, _switching = false, _historyOpen = false;

  /// 交给 Host: on its way; taken by the Host; why it was not.
  bool _handing = false, _handed = false;
  String? _handFailed;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    try {
      final l = await widget.source.list();
      if (mounted) {
        setState(() {
          _list = l;
          _failed = null;
        });
      }
    } catch (e) {
      if (mounted) setState(() => _failed = '$e');
    }
    if (_historyOpen) await _loadHistory();
  }

  Future<void> _loadHistory() async {
    try {
      final l = await widget.source.list(days: 90);
      if (mounted) setState(() => _history = secOrdered(l.findings));
    } catch (_) {
      if (mounted) setState(() => _history ??= const []);
    }
  }

  Future<void> _scan() async {
    final w = context.pagesWords;
    setState(() {
      _scanning = true;
      _note = null;
    });
    try {
      final r = await widget.source.scan();
      final note = switch (r) {
        SecScan(elsewhere: final who?) => who.name.isEmpty ? w.secNotHereNobody : w.secNotHere(who.name),
        SecScan(busy: true) => w.secBusy,
        SecScan(error: final e?) => w.secFailed(e),
        _ => null,
      };
      if (mounted) setState(() => _note = note);
      await _load();
    } catch (e) {
      if (mounted) setState(() => _note = w.secFailed('$e'));
    } finally {
      if (mounted) setState(() => _scanning = false);
    }
  }

  /// 「现在是 X 在查，换到这台吗？」
  Future<bool> _takeFrom(String name) async {
    final w = context.pagesWords;
    final ok = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        key: const Key('sec-take-dialog'),
        content: Text(w.secTakeAsk(name)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(c, false), child: Text(c.commonWords.cancel)),
          TextButton(key: const Key('sec-take'), onPressed: () => Navigator.pop(c, true), child: Text(w.secTake)),
        ],
      ),
    );
    return ok == true;
  }

  Future<void> _switch(bool on) async {
    final w = context.pagesWords;
    final status = _list?.status;
    if (on && status != null && status.elsewhere && !await _takeFrom(status.summarizer!.name)) return;
    if (!mounted) return;
    setState(() {
      _switching = true;
      _note = null;
    });
    try {
      final r = await widget.source.setOn(on, take: on && (status?.elsewhere ?? false));
      // Taken meanwhile by another: asked as above.
      if (r.heldBy case final who? when mounted) {
        if (!await _takeFrom(who.name)) return;
        await widget.source.setOn(true, take: true);
      }
      await _load();
    } catch (e) {
      if (mounted) setState(() => _note = w.secFailed('$e'));
    } finally {
      if (mounted) setState(() => _switching = false);
    }
  }

  /// 交给 Host: the words to this computer's Host, which opens the crew and registers it (spec §5.3「谁开」).
  Future<void> _hand() async {
    final w = context.pagesWords;
    setState(() {
      _handing = true;
      _handFailed = null;
    });
    try {
      await widget.source.handToHost(secHandWords);
      if (mounted) setState(() => _handed = true);
    } catch (e) {
      if (mounted) setState(() => _handFailed = w.secFailed('$e'));
    } finally {
      if (mounted) setState(() => _handing = false);
    }
  }

  Future<void> _open(SecFinding f) async {
    await Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => SecDetail(source: widget.source, finding: f)));
    if (mounted) await _load();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    final muted = TextStyle(color: t.muted);
    final l = _list;
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text(w.secTitle, style: TextStyle(color: t.text))),
      body: ListView(key: const Key('sec-page'), padding: const EdgeInsets.all(16), children: [
        if (l == null && _failed == null) Text(w.secLoading, style: muted),
        if (l == null && _failed != null) Text(w.secCantRead(_failed!), style: muted),
        if (l != null) ..._top(l.status, t, w),
        if (_note != null) alertText(context, _note!, key: const Key('sec-note')),
        if (l != null) ..._body(l, t, w),
      ]),
    );
  }

  List<Widget> _top(SecStatus s, RappTokens t, PagesL10n w) {
    final muted = TextStyle(color: t.muted);
    final source = widget.source;
    return [
      if (source.canSwitch)
        SwitchListTile(
          key: const Key('sec-switch'),
          contentPadding: EdgeInsets.zero,
          title: Text(w.secScheduled, style: TextStyle(color: t.text)),
          value: s.on,
          onChanged: _switching ? null : _switch,
        )
      else
        Text(w.secPhoneNote, key: const Key('sec-phone-note'), style: muted),
      if (s.summarizer case final who? when !source.canSwitch || !s.me)
        Text(w.secWhoChecks(who.name), key: const Key('sec-who'), style: muted)
      else if (s.summarizer == null)
        Text(w.secNobody, key: const Key('sec-who'), style: muted),
      if (s.both.length > 1) alertText(context, w.secBoth(s.both.join(w.secAnd)), key: const Key('sec-both')),
      const SizedBox(height: 12),
      Row(children: [
        FilledButton.tonal(
          key: const Key('sec-scan'),
          onPressed: _scanning ? null : _scan,
          child: Row(mainAxisSize: MainAxisSize.min, children: [
            if (_scanning) ...[
              SizedBox(
                  key: const Key('sec-scan-busy'),
                  width: 14,
                  height: 14,
                  child: CircularProgressIndicator(strokeWidth: 2, color: t.muted)),
              const SizedBox(width: 8),
            ],
            Text(_scanning ? w.secChecking : w.secCheckNow),
          ]),
        ),
      ]),
      ..._crew(s, t, w),
      const SizedBox(height: 12),
    ];
  }

  /// Who patrols with this one (spec §5.3): the crew on duty; else, where this one sums up, 交给 Host, or that there is
  /// no Host here to hand it to. A phone has no Host of its own: only the crew line.
  List<Widget> _crew(SecStatus s, RappTokens t, PagesL10n w) {
    final muted = TextStyle(color: t.muted);
    if (s.crew case final c?) {
      return [
        const SizedBox(height: 12),
        Text(c.missedTwice ? w.secCrewMissed(c.name) : w.secCrewOn(c.name),
            key: const Key('sec-crew'), style: TextStyle(color: c.missedTwice ? t.warn : t.text)),
      ];
    }
    if (!widget.source.canSwitch || !s.me) return const [];
    return switch (s.host) {
      true => [
          const SizedBox(height: 12),
          Wrap(spacing: 12, runSpacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
            OutlinedButton(key: const Key('sec-hand'), onPressed: _handing ? null : _hand, child: Text(w.secHand)),
            if (_handed && _handFailed == null) Text(w.secHandSent, key: const Key('sec-hand-sent'), style: muted),
          ]),
          if (_handFailed case final why?) alertText(context, why, key: const Key('sec-hand-failed')),
        ],
      false => [const SizedBox(height: 12), Text(w.secNoHost, key: const Key('sec-no-host'), style: muted)],
      null => const [],
    };
  }

  List<Widget> _body(SecList l, RappTokens t, PagesL10n w) {
    final muted = TextStyle(color: t.muted);
    final s = l.status;
    final daily = secDailyLine(s, w);
    final findings = secOrdered(l.findings);
    return [
      if (daily != null) Text(daily, key: const Key('sec-daily'), style: TextStyle(color: t.text)),
      if (s.coverage.isNotEmpty) ...[
        const SizedBox(height: 12),
        Text(w.secCoverage, style: muted.copyWith(fontWeight: FontWeight.w600)),
        for (final (i, c) in s.coverage.indexed) Text(c, key: Key('sec-coverage-$i'), style: muted),
      ],
      const SizedBox(height: 12),
      if (findings.isEmpty) Text(w.secNone, key: const Key('sec-none'), style: muted),
      for (final f in findings) _row(f, 'sec-finding', t, w),
      const SizedBox(height: 8),
      ExpansionTile(
        key: const Key('sec-history'),
        tilePadding: EdgeInsets.zero,
        title: Text(w.secHistory, style: TextStyle(color: t.text)),
        iconColor: t.muted,
        collapsedIconColor: t.muted,
        onExpansionChanged: (open) {
          _historyOpen = open;
          if (open) _loadHistory();
        },
        children: [
          if (_history == null) Text(w.secLoading, style: muted),
          if (_history case final h? when h.isEmpty) Text(w.secNone, style: muted),
          for (final f in _history ?? const <SecFinding>[]) _row(f, 'sec-history', t, w),
        ],
      ),
      ExpansionTile(
        key: const Key('sec-allow'),
        tilePadding: EdgeInsets.zero,
        title: Text(w.secMarkedNormal, style: TextStyle(color: t.text)),
        iconColor: t.muted,
        collapsedIconColor: t.muted,
        children: [
          if (l.allow.isEmpty) Text(w.secNone, style: muted),
          for (final (i, a) in l.allow.indexed)
            ListTile(
              key: Key('sec-allow-$i'),
              contentPadding: EdgeInsets.zero,
              title: Text([a.rule, a.fp8, ?a.scope].where((x) => x.isNotEmpty).join(' · '), style: TextStyle(color: t.text)),
              subtitle: Text(
                  a.mine
                      ? w.secAlso(w.secActMine, w.secForGood)
                      : switch (a.until) { final u? => w.secUntil(secDate(u)), null => w.secForGood },
                  style: muted),
            ),
        ],
      ),
    ];
  }

  /// One finding: its level, its title, when and who; a tap opens it.
  Widget _row(SecFinding f, String prefix, RappTokens t, PagesL10n w) {
    final muted = TextStyle(color: t.muted);
    final color = secLevelColor(f.level, t);
    final who = f.subject.name ?? f.subject.id ?? f.subject.fp8 ?? f.from?.ip2;
    final when = f.last ?? f.first;
    final sub = [if (when != null) secWhen(when, w), ?who, if (!f.open || f.state == secSeen) secStateWord(f.state, w)].join(' · ');
    return InkWell(
      key: Key('$prefix-${f.id}'),
      borderRadius: BorderRadius.circular(t.r),
      onTap: () => _open(f),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 8),
        child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
            decoration: BoxDecoration(border: t.frame(color), borderRadius: BorderRadius.circular(t.r)),
            child: Text(secLevelWord(f.level, w), style: TextStyle(color: color, fontWeight: FontWeight.w600)),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
              Text(f.title, maxLines: 3, overflow: TextOverflow.ellipsis, style: TextStyle(color: f.open ? t.text : t.muted)),
              if (sub.isNotEmpty) Text(sub, maxLines: 1, overflow: TextOverflow.ellipsis, style: muted),
            ]),
          ),
          Icon(Icons.chevron_right, color: t.muted, size: 18),
        ]),
      ),
    );
  }
}
