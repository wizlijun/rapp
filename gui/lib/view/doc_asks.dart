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
  List<Map<Object?, Object?>>? _conflicts, _covered;
  var _failed = false;

  /// Settled here: the device may still list them.
  final _settled = <String>{};
  (int, int)? _counts;

  (int, int)? get _countsNow => switch (widget.work.more) { final m? => (m.conflicts, m.covered), null => null };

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
    if (_counts == _countsNow) return;
    _counts = _countsNow;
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
      });
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    }
  }

  Future<void> _settle(String id, Map<String, dynamic> act) async {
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
        [...?all?.where((x) => x[id] is String && !_settled.contains(x[id]))];
    final conflicts = left(_conflicts, 'id'), covered = left(_covered, 'mid');
    return DocSubPage(title: w.docAsksTitle, children: [
      if (_failed) Text(w.docNotLoaded(widget.work.device), key: const Key('doc-asks-failed'), style: muted),
      if (!_failed && _conflicts != null && conflicts.isEmpty && covered.isEmpty)
        Text(w.docNothingLeft, key: const Key('doc-asks-none'), style: muted),
      for (final c in conflicts) _conflict(t, w, c),
      for (final c in covered) _coveredRow(t, w, c),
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
    Widget take(String what, String label) => RappButton.secondary(
        key: Key('doc-take-$what-$id'),
        label: label,
        onPressed: () => unawaited(_settle(id, {'kind': 'pick', 'conflict': id, 'take': what})));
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
          take('now', w.docTakeNow),
          take('both', w.docTakeBoth),
          take('file', w.docTakeFile),
        ]),
      ]),
    );
  }

  Widget _coveredRow(RappTokens t, PhoneL10n w, Map<Object?, Object?> c) {
    final mid = c['mid'] as String;
    return Padding(
      key: Key('doc-covered-$mid'),
      padding: const EdgeInsets.only(bottom: 24),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(w.docCoveredTitle, style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
        _head(t, w.docMine),
        DocQuote('${c['new'] ?? ''}'),
        _head(t, w.docCurrent),
        DocQuote('${c['old'] ?? ''}'),
        const SizedBox(height: 12),
        Wrap(spacing: 8, runSpacing: 8, children: [
          RappButton.secondary(
              key: Key('doc-redo-$mid'),
              label: w.docRestoreEdit,
              onPressed: () => unawaited(_settle(mid, {'kind': 'redo', 'of': mid}))),
          RappButton.quiet(
              key: Key('doc-skip-$mid'),
              label: w.docLeaveIt,
              onPressed: () => unawaited(_settle(mid, {'kind': 'skip', 'of': mid}))),
        ]),
      ]),
    );
  }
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
      'git' => w.docNotesGit,
      final why => i['state'] == 'stuck' ? DocWork.whyNotWord(w, why is String ? why : '') : null,
    };
  }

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
              Text(nameOf('${i['path'] ?? ''}'), style: small),
              const SizedBox(height: 4),
              if (i['text'] case final String text when text.isNotEmpty) DocQuote(text, maxLines: 8),
              if (_why(w, i) case final why?) Padding(padding: const EdgeInsets.only(top: 4), child: Text(why, style: small)),
              const SizedBox(height: 8),
              Wrap(spacing: 8, runSpacing: 8, children: [
                if (i['text'] case final String text when text.isNotEmpty)
                  RappButton.secondary(
                    key: Key('doc-out-copy-$mid'),
                    label: w.docCopy,
                    onPressed: () {
                      unawaited(Clipboard.setData(ClipboardData(text: text)));
                      sayBar(ScaffoldMessenger.of(context), w.docCopied);
                    },
                  ),
                // Gone for good, so it takes two taps.
                PhoneHoldButton(
                    key: Key('doc-out-drop-$mid'), label: w.docDrop, armKey: mid, risky: true, dense: true, onSend: () => unawaited(_drop(mid))),
              ]),
            ]),
          ),
    ]);
  }
}
