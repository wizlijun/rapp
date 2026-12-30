// A finding in full (security patrol spec §6.4 sketches 1 and 2): who, from where (the whole IP, only on the owner's
// pages), what it went for, how many, what it caused, what to do; and its buttons (§6.5). 「吊销这台」 on a computer asks,
// then revokes through this computer's service; on a phone it only explains (Q1 B): the relay's command to hand to its
// admin, and that a computer can do it. Opening a new one marks it 已看.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../ui/alert_marks.dart';
import '../ui/popup_motion.dart';
import '../ui/tokens.dart';
import 'sec_model.dart';
import 'sec_page.dart' show secDate, secLevelColor, secLevelWord, secStateWord, secWhen;
import 'sec_source.dart';

/// The relay's command that revokes [s] (`rapp-relay revoke <ID|fingerprint>`).
String secRevokeCommand(SecSubject s) => 'rapp-relay revoke ${s.revokeKey ?? s.id ?? ''}'.trimRight();

class SecDetail extends StatefulWidget {
  const SecDetail({super.key, required this.source, required this.finding});
  final SecSource source;
  final SecFinding finding;

  @override
  State<SecDetail> createState() => _SecDetailState();
}

class _SecDetailState extends State<SecDetail> {
  late SecFinding _f = widget.finding;
  bool _busy = false;
  String? _note;

  /// [_note] says it was done, not that it went wrong.
  bool _noteOk = false;

  @override
  void initState() {
    super.initState();
    if (_f.state == secNew) {
      widget.source.act(_f.id, 'seen').then((f) {
        if (f != null && mounted) setState(() => _f = f);
      }, onError: (_) {});
    }
  }

  Future<void> _act(String act) async {
    final w = context.pagesWords;
    setState(() {
      _busy = true;
      _note = null;
      _noteOk = false;
    });
    try {
      final f = await widget.source.act(_f.id, act);
      if (!mounted) return;
      setState(() => _f = f ?? _f);
      if (act == 'seen') Navigator.of(context).maybePop();
    } catch (e) {
      if (mounted) setState(() => _note = w.secFailed('$e'));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _revoke() => widget.source.canSwitch ? _revokeHere() : _revokeHow();

  /// On a computer: asks, and only 吊销 sends `sec_revoke`; then says what came of it.
  Future<void> _revokeHere() async {
    final w = context.pagesWords;
    final s = _f.subject;
    final name = s.name ?? s.id ?? s.fp8 ?? '';
    final target = s.revokeKey ?? s.id;
    if (target == null) return _revokeHow();
    final yes = await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        key: const Key('sec-revoke-confirm'),
        title: Text(w.secRevokeAsk(name)),
        content: Text(w.secRevokeAskBody),
        actions: [
          TextButton(
              key: const Key('sec-revoke-no'), autofocus: true, onPressed: () => Navigator.pop(c, false), child: Text(c.commonWords.cancel)),
          TextButton(
            key: const Key('sec-revoke-yes'),
            style: TextButton.styleFrom(foregroundColor: RappTokens.of(c).danger),
            onPressed: () => Navigator.pop(c, true),
            child: Text(w.secRevokeYes),
          ),
        ],
      ),
    );
    if (yes != true || !mounted) return;
    setState(() {
      _busy = true;
      _note = null;
      _noteOk = false;
    });
    try {
      final r = await widget.source.revoke(target);
      if (!mounted) return;
      setState(() {
        _noteOk = r.ok;
        _note = r.ok
            ? (r.changed ? w.secRevokeDone(name) : w.secRevokeAlready(name))
            : r.msg ?? w.secFailed(r.error ?? '');
      });
    } catch (e) {
      if (mounted) setState(() => _note = w.secFailed('$e'));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// On a phone: the relay's command to hand to its admin, and that a computer can do it.
  Future<void> _revokeHow() async {
    final w = context.pagesWords;
    final t = RappTokens.of(context);
    final command = secRevokeCommand(_f.subject);
    await showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => AlertDialog(
        key: const Key('sec-revoke-dialog'),
        content: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.start, children: [
          Text(w.secRevokeBody),
          const SizedBox(height: 8),
          SelectableText(command, key: const Key('sec-revoke-command'), style: t.monoOf(TextStyle(color: t.text))),
          const SizedBox(height: 8),
          Text(w.secRevokeOnComputer, style: TextStyle(color: t.muted)),
        ]),
        actions: [
          TextButton(
            key: const Key('sec-revoke-copy'),
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: command));
              if (c.mounted) Navigator.pop(c);
            },
            child: Text(c.commonWords.copy),
          ),
          TextButton(onPressed: () => Navigator.pop(c), child: Text(c.commonWords.close)),
        ],
      ),
    );
  }

  /// A button's words, by what the service calls it.
  String _label(String action, PagesL10n w) => switch (secActOf(action)) {
        'ok' => w.secActOk,
        'quiet' => w.secActQuiet,
        'mine' => w.secActMine,
        'revoke' => w.secActRevoke,
        'seen' => w.secActLater,
        _ => action,
      };

  List<(String, String)> _lines(PagesL10n w) {
    final f = _f;
    final s = f.subject;
    final out = <(String, String)>[];
    if (s.name != null || s.id != null || s.fp8 != null) {
      final name = s.name ?? s.id ?? s.fp8!;
      final who = s.name != null && s.id != null ? w.secParen(name, s.id!) : name;
      out.add(('who', w.secLine(w.secWho, w.secAlso(who, s.mine ? w.secMine : w.secNotMine))));
    }
    if (f.from case final from?) {
      final ip = switch (from.seen) { null => from.ip, true => w.secParen(from.ip, w.secSeenBefore), false => w.secParen(from.ip, w.secNeverSeen) };
      out.add(('from', w.secLine(w.secFrom, ip)));
    }
    if (f.target case final to?) {
      out.add(('target', w.secLine(w.secTarget, RegExp(r'^\d+$').hasMatch(to) && to.length >= 6 ? w.secTargetId(to) : to)));
    }
    if (f.first case final first?) {
      final last = f.last ?? first;
      final sameDay = first.year == last.year && first.month == last.month && first.day == last.day;
      String hm(DateTime d) => '${d.hour.toString().padLeft(2, '0')}:${d.minute.toString().padLeft(2, '0')}';
      final span = first == last ? secWhen(first, w) : '${secWhen(first, w)}–${sameDay ? hm(last) : secWhen(last, w)}';
      out.add(('count', w.secLine(w.secCount, w.secCountSpan(span, f.count))));
    }
    if (f.effect case final e?) {
      var said = e.waves > 0 ? (e.byIp ? w.secLocksIp(e.waves, e.maxSecs) : w.secLocks(e.waves, e.maxSecs)) : w.secLocked;
      final hit = [for (final h in e.hit) h.name ?? h.id ?? h.fp8 ?? ''].where((n) => n.isNotEmpty).toList();
      if (hit.isNotEmpty) said = w.secAlso(said, w.secHit(hit.join(w.secListSep)));
      out.add(('effect', w.secLine(w.secEffect, said)));
    }
    if (f.fix case final fix?) out.add(('fix', w.secLine(w.secFix, fix)));
    if (f.note case final note?) out.add(('note', w.secLine(w.secNote, note)));
    if (f.quietUntil case final q?) out.add(('quiet', w.secQuietUntil(secDate(q))));
    return out;
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    final f = _f;
    final muted = TextStyle(color: t.muted);
    final heading = [w.secHeading(secLevelWord(f.level, w)), ?f.hint, if (!f.open) secStateWord(f.state, w)].join(' · ');
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text(w.secTitle, style: TextStyle(color: t.text))),
      body: ListView(key: const Key('sec-detail'), padding: const EdgeInsets.all(16), children: [
        Text(heading, key: const Key('sec-detail-heading'), style: TextStyle(color: secLevelColor(f.level, t), fontWeight: FontWeight.w600)),
        const SizedBox(height: 12),
        Text(f.title, key: const Key('sec-detail-title'), style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
        const SizedBox(height: 8),
        for (final (k, line) in _lines(w))
          Padding(
            padding: const EdgeInsets.only(bottom: 4),
            child: Text('- $line', key: Key('sec-line-$k'), style: TextStyle(color: t.text)),
          ),
        const SizedBox(height: 4),
        Text([f.id, if (f.rule.isNotEmpty) f.rule.join(w.secListSep)].join(' · '), style: muted),
        if (_note != null) ...[
          const SizedBox(height: 8),
          _noteOk
              ? Text(_note!, key: const Key('sec-detail-note'), style: TextStyle(color: t.ok))
              : alertText(context, _note!, key: const Key('sec-detail-note')),
        ],
        const SizedBox(height: 16),
        Wrap(spacing: 8, runSpacing: 8, children: [
          for (final a in f.actions)
            if (secActOf(a) case final act?)
              OutlinedButton(
                key: Key('sec-act-$act'),
                onPressed: _busy ? null : () => act == 'revoke' ? _revoke() : _act(act),
                child: Text(_label(a, w)),
              ),
        ]),
      ]),
    );
  }
}
