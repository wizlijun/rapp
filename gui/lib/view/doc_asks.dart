// What only the person can settle about their own changes (live documents step 2 spec §7.4, §7.5, §11): a paragraph that both
// sides changed, a change that somebody wrote over, and one that cannot get to its device.
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/phone/phone_l10n.dart';
import '../l10n/words.dart';
import '../phone/hold_button.dart';
import '../ui/controls.dart';
import '../ui/say_bar.dart';
import '../ui/tokens.dart';
import 'doc_work.dart';
import 'show_copy.dart' show nameOf;

/// The paragraphs that were changed on both sides, and the person's changes that were written over.
class DocAsksPage extends StatefulWidget {
  const DocAsksPage(this.work, {super.key});
  final DocWork work;

  @override
  State<DocAsksPage> createState() => _DocAsksPageState();
}

class _DocAsksPageState extends State<DocAsksPage> {
  /// null: nobody has said yet.
  List<Map<Object?, Object?>>? _conflicts, _covered, _redone;
  var _failed = false;

  /// Settled here: the device lists them until it hears of it. By their numbers and what they say now: it asks again when that
  /// has changed.
  final _settled = <(String, Object?)>{};
  (int, int, int, int)? _counts;

  (int, int, int, int)? get _countsNow =>
      switch (widget.work.more) { final m? => (m.conflicts, m.covered, m.waiting, m.redone), null => null };

  @override
  void initState() {
    super.initState();
    _counts = _countsNow;
    widget.work.addListener(_changed);
    unawaited(_load());
  }

  @override
  void dispose() {
    widget.work.removeListener(_changed);
    super.dispose();
  }

  void _changed() {
    final was = _counts, now = _countsNow;
    if (was == now) return;
    _counts = now;
    // All was heard there: what it lists still is to be settled.
    if (was != null && now != null && was.$3 > 0 && now.$3 == 0) _settled.clear();
    unawaited(_load());
  }

  Future<void> _load() async {
    List<Map<Object?, Object?>> rows(Object? v) => [for (final x in v is List ? v : const []) if (x is Map) x.cast<Object?, Object?>()];
    try {
      final m = await widget.work.desk.read('asks');
      if (!mounted) return;
      setState(() {
        _failed = false;
        _conflicts = rows(m['conflicts']);
        _covered = rows(m['covered']);
        _redone = rows(m['redone']);
      });
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    }
  }

  Future<void> _settle((String, Object?) id, Map<String, dynamic> act) async {
    final bar = ScaffoldMessenger.of(context), w = context.phoneWords;
    setState(() => _settled.add(id));
    try {
      await widget.work.send(act);
    } catch (e) {
      sayBar(bar, notKeptWord(w, e));
      if (mounted) setState(() => _settled.remove(id));
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final muted = TextStyle(color: t.muted);
    List<Map<Object?, Object?>> left(List<Map<Object?, Object?>>? all, String id) =>
        [...?all?.where((x) => x[id] is String && !_settled.contains((x[id], x['now'])))];
    final conflicts = left(_conflicts, 'id'), covered = left(_covered, 'mid'), redone = left(_redone, 'mid');
    return DocSubPage(title: w.docAsksTitle, children: [
      if (_failed) Text(w.docNotLoaded(widget.work.device), key: const Key('doc-asks-failed'), style: muted),
      if (!_failed && _conflicts != null && conflicts.isEmpty && covered.isEmpty && redone.isEmpty)
        Text(w.docNothingLeft, key: const Key('doc-asks-none'), style: muted),
      for (final c in conflicts) _conflict(t, w, c),
      for (final c in covered) _coveredRow(t, w, c),
      for (final c in redone) _putBackRow(t, w, c, c['mid'] as String),
    ]);
  }

  Widget _head(RappTokens t, String text) => Padding(
        padding: const EdgeInsets.only(top: 8, bottom: 4),
        child: Text(text, style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
      );

  Widget _heading(RappTokens t, Object? heading) => heading is String && heading.isNotEmpty
      ? Text(heading, style: TextStyle(color: t.text, fontWeight: FontWeight.w600))
      : const SizedBox.shrink();

  Widget _conflict(RappTokens t, PhoneL10n w, Map<Object?, Object?> c) {
    final id = c['id'] as String, now = c['now'];
    final gone = now is! String || now.isEmpty;
    if (c['para'] case {'now': final String block} when !gone && block.contains(now)) return _sentence(t, w, c, id, now, block);
    Widget take(String what, String label) => RappButton.secondary(
        key: Key('doc-take-$what-$id'),
        label: label,
        onPressed: () => unawaited(_settle((id, now), {'kind': 'pick', 'conflict': id, 'take': what})));
    return Padding(
      key: Key('doc-conflict-$id'),
      padding: const EdgeInsets.only(bottom: 24),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        _heading(t, c['heading']),
        _head(t, w.docMine),
        DocQuote('${c['mine'] ?? ''}'),
        _head(t, w.docCurrent),
        gone ? Text(w.docGonePara, style: TextStyle(color: t.muted)) : DocQuote(now),
        const SizedBox(height: 12),
        Wrap(spacing: 8, runSpacing: 8, children: [
          take('mine', w.docTakeMine),
          take('now', gone ? w.docLeaveGone : w.docTakeNow),
          if (!gone) take('both', w.docTakeBoth),
          take('file', w.docTakeFile),
        ]),
      ]),
    );
  }

  /// One sentence that both sides changed (step 3 spec §10): its paragraph as it is now, the sentence there side by side.
  Widget _sentence(RappTokens t, PhoneL10n w, Map<Object?, Object?> c, String id, String now, String block) {
    final at = block.indexOf(now);
    final before = block.substring(0, at).trimRight(), after = block.substring(at + now.length).trimLeft();
    final body = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.muted);
    Widget take(String what, String label) => RappButton.secondary(
        key: Key('doc-take-$what-$id'),
        label: label,
        onPressed: () => unawaited(_settle((id, now), {'kind': 'pick', 'conflict': id, 'take': what})));
    Widget side(String head, String text) => Expanded(
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [_head(t, head), DocQuote(text)]),
        );
    return Padding(
      key: Key('doc-conflict-$id'),
      padding: const EdgeInsets.only(bottom: 24),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(w.docSentenceBoth, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
        if (c['heading'] case final String heading when heading.isNotEmpty) _head(t, heading),
        if (before.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 4), child: Text(before, key: Key('doc-around-$id-before'), style: body)),
        Row(
          key: Key('doc-sides-$id'),
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [side(w.docMine, '${c['mine'] ?? ''}'), const SizedBox(width: 12), side(w.docCurrent, now)],
        ),
        if (after.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 4), child: Text(after, key: Key('doc-around-$id-after'), style: body)),
        const SizedBox(height: 12),
        Wrap(spacing: 8, runSpacing: 8, children: [
          take('mine', w.docTakeMine),
          take('now', w.docTakeNow),
          take('both', w.docKeepBothSentences),
          take('file', w.docTakeFile),
        ]),
      ]),
    );
  }

  /// Takes back what was put back by itself (step 3 spec §7): what wrote over the person's goes in again — it is what was
  /// there before their change, `old` — and the put-back (`redo-<mid>`) is let be.
  Future<void> _undoPutBack(Map<Object?, Object?> c) async {
    final bar = ScaffoldMessenger.of(context), w = context.phoneWords;
    final mid = c['mid'] as String;
    String said(Object? v) => v is String ? v : '';
    final over = said(c['old']);
    setState(() => _settled.add((mid, null)));
    try {
      await widget.work.send({
        'kind': 'edit',
        'edit': {'heading': said(c['heading']), 'old': said(c['new']), 'new': over, 'before': '', 'after': ''},
      });
      await widget.work.send({'kind': 'skip', 'of': mid});
    } catch (e) {
      sayBar(bar, notKeptWord(w, e));
      if (mounted) setState(() => _settled.remove((mid, null)));
    }
  }

  Widget _coveredRow(RappTokens t, PhoneL10n w, Map<Object?, Object?> c) {
    final mid = c['mid'] as String;
    return Padding(
      key: Key('doc-covered-$mid'),
      padding: const EdgeInsets.only(bottom: 24),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(w.docCoveredTitle, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
        if (c['heading'] case final String heading when heading.isNotEmpty) _head(t, heading),
        _head(t, w.docMine),
        DocQuote('${c['new'] ?? ''}'),
        _head(t, w.docCurrent),
        DocQuote('${c['old'] ?? ''}'),
        const SizedBox(height: 12),
        Wrap(spacing: 8, runSpacing: 8, children: [
          RappButton.secondary(
              key: Key('doc-redo-$mid'),
              label: w.docRestoreEdit,
              onPressed: () => unawaited(_settle((mid, null), {'kind': 'redo', 'of': mid}))),
          RappButton.quiet(
              key: Key('doc-skip-$mid'),
              label: w.docLeaveIt,
              onPressed: () => unawaited(_settle((mid, null), {'kind': 'skip', 'of': mid}))),
        ]),
      ]),
    );
  }

  /// A change written over that was put back by itself: it can be taken back, or let be.
  Widget _putBackRow(RappTokens t, PhoneL10n w, Map<Object?, Object?> c, String mid) => Padding(
        key: Key('doc-covered-$mid'),
        padding: const EdgeInsets.only(bottom: 24),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Text(w.docPutBack, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
          if (c['heading'] case final String heading when heading.isNotEmpty) _head(t, heading),
          _head(t, w.docMine),
          DocQuote('${c['new'] ?? ''}'),
          const SizedBox(height: 12),
          Wrap(spacing: 8, runSpacing: 8, children: [
            RappButton.secondary(key: Key('doc-undo-$mid'), label: w.docUndoPutBack, onPressed: () => unawaited(_undoPutBack(c))),
            RappButton.quiet(
                key: Key('doc-keep-$mid'),
                label: w.docKeepPutBack,
                onPressed: () => unawaited(_settle((mid, null), {'kind': 'skip', 'of': mid}))),
          ]),
        ]),
      );
}

/// What has not got to the device, of all its documents: to copy, or to give up.
class DocOutPage extends StatefulWidget {
  const DocOutPage(this.work, {super.key});
  final DocWork work;

  @override
  State<DocOutPage> createState() => _DocOutPageState();
}

class _DocOutPageState extends State<DocOutPage> {
  List<Map<String, dynamic>>? _items;

  @override
  void initState() {
    super.initState();
    widget.work.addListener(_load);
    unawaited(_load());
  }

  @override
  void dispose() {
    widget.work.removeListener(_load);
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final items = await widget.work.desk.out();
      if (mounted) setState(() => _items = items);
    } catch (_) {
      // Without a hub the list stays as it was.
    }
  }

  Future<void> _drop(String mid) async {
    try {
      await widget.work.drop(mid);
    } catch (_) {}
    await _load();
  }

  /// Why it did not go yet, or cannot (rust/hub/src/docs_out.rs); null: only because its device was not reached.
  String? _why(PhoneL10n w, Map<String, dynamic> i) {
    final device = widget.work.device;
    return switch (i['why']) {
      'off' => w.docEditOff(device),
      'old' => w.docOld(device),
      'login' => w.docLogin(device),
      'busy' => w.docWaiting,
      'full' => w.docKeptFull(device),
      'git' => i['kind'] == 'note' ? w.docNotesGit : w.viewLiveGit,
      'fence' => w.docNotesFence,
      _ when i['state'] != 'stuck' => null,
      // Those of the service (rust/service/src/docs/place.rs).
      'vault' || 'place' || 'kind' || 'too_big' || 'link' || 'owner' || 'readonly' || 'fs' => DocWork.whyNotWord(w, i['why'] as String),
      // And why a change cannot be made there (put.rs, notes.rs, rapp-docs `marks`).
      'git_version' => w.docVersionGit,
      'overlap' => w.docOverlap,
      'no_place' => w.docNoPlace,
      'no_note' => w.docNoNote,
      'no version' => w.docNoVersion,
      'gone' => w.docGone,
      'no session' || 'not handed over' => w.docEnded,
      'too big' => w.docNotHere,
      _ => w.docNotTaken(device),
    };
  }

  /// What was done.
  String? _kind(PhoneL10n w, Object? kind) => switch (kind) {
        'edit' => w.docEditPara,
        'note' => w.docNote,
        'pick' => w.docAsksTitle,
        'restore' => w.docRestoreThis,
        'redo' => w.docRestoreEdit,
        'skip' => w.docLeaveIt,
        _ => null,
      };

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final items = _items;
    return DocSubPage(title: w.docOutTitle, children: [
      if (items != null && items.isEmpty) Text(w.docNothingLeft, key: const Key('doc-out-none'), style: TextStyle(color: t.muted)),
      for (final i in items ?? const <Map<String, dynamic>>[])
        if (i['mid'] case final String mid)
          Padding(
            key: Key('doc-out-$mid'),
            padding: const EdgeInsets.only(bottom: 20),
            child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              Text([nameOf('${i['path'] ?? ''}'), ?_kind(w, i['kind'])].join(' · '), style: small),
              const SizedBox(height: 4),
              if (i['text'] case final String text when text.isNotEmpty) DocQuote(text, maxLines: 8),
              if (_why(w, i) case final why?) Padding(padding: const EdgeInsets.only(top: 4), child: Text(why, style: small)),
              const SizedBox(height: 8),
              Row(children: [
                if (i['text'] case final String text when text.isNotEmpty) ...[
                  RappButton.secondary(
                    key: Key('doc-out-copy-$mid'),
                    label: w.docCopy,
                    onPressed: () {
                      unawaited(Clipboard.setData(ClipboardData(text: text)));
                      sayBar(ScaffoldMessenger.of(context), w.docCopied);
                    },
                  ),
                  const SizedBox(width: 8),
                ],
                // Gone for good, so it takes two taps.
                SizedBox(
                  width: 160,
                  child: PhoneHoldButton(
                      key: Key('doc-out-drop-$mid'), label: w.docDrop, armKey: mid, risky: true, dense: true, onSend: () => unawaited(_drop(mid))),
                ),
              ]),
            ]),
          ),
    ]);
  }
}
