// Another computer keeps a document from now on (live documents step 3 spec §11, §13.1; C group contract §1.7–§1.11): only the
// person does it, on a phone, while the computer that has it cannot be asked. The hub asks the others whether they have the same
// one and how it differs from what this phone shows; the person picks one, and is asked once more. What this phone has not sent
// yet goes there. Afterwards the page there says since when it is kept there, and what was changed on the first one after
// that, which can be brought over one change at a time, or the document switched back.
import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';

import '../canvas/canvas_controller.dart' show canvasTime;
import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';
import '../ui/tokens.dart';
import 'doc_versions.dart' show CompareView, DocComparedPage, compareSum;
import 'doc_work.dart';
import 'live_doc.dart' show DocSwitched;

/// A document on another device: where the page goes when it is kept there now.
typedef DocTarget = ({String id, String name, String addr});

/// What the hub does to move a document to another computer ([HubLive] is one).
abstract class DocMover {
  /// Who else has it (\`doc_where\`): \`{home, there:[{id,name,path,rev,n,at,size,sum?,parts?}], unsent}\`. Throws when the hub
  /// cannot say.
  Future<Map<String, dynamic>> where();

  /// Has device [id] keep it from now on, as its [path] ('': where it came from). Throws a HubException with the word of the
  /// device when that does not go through.
  Future<DocTarget> switchTo(String id, String path);

  /// What its first device changed since it came here (\`doc_behind\`): \`{name, parts, sum}\`. Throws when that cannot be asked.
  Future<Map<String, dynamic>> behind();

  /// The document is kept elsewhere now: where to open instead, each time the hub says so.
  Stream<DocTarget> get moves;
}

/// Opens the document [addr] of [device] on a page of its own, from [context]; false when that cannot be done here. The app
/// sets it; a page that is moved closes itself and calls it.
bool Function(BuildContext context, String device, String addr)? openLiveDocAt;

/// The session and the path in `rapp://device/session/path`; null when it is no such address.
({String term, String path})? docPlaceOf(String addr) {
  if (!addr.startsWith('rapp://')) return null;
  final parts = addr.substring('rapp://'.length).split('/');
  if (parts.length < 3 || parts[0].isEmpty || parts[1].isEmpty) return null;
  String decoded(String s) {
    try {
      return Uri.decodeComponent(s);
    } on ArgumentError {
      return s;
    }
  }

  return (term: decoded(parts[1]), path: '/${parts.skip(2).map(decoded).join('/')}');
}

/// When something was, in words.
String _when(int ms) => canvasTime(ms ~/ 1000, clock.now());

/// Asks once more before a switch (§11.3): changes made on [old] afterwards do not come over by themselves.
Future<bool> askToSwitch(BuildContext context, String old) async {
  final w = context.phoneWords, cancel = context.commonWords.cancel;
  final metrics = ControlMetrics.maybeOf(context);
  return await showDialog<bool>(
        context: context,
        animationStyle: popupMotion(context),
        builder: (c) => ControlMetrics(
          minHeight: metrics?.minHeight,
          child: AlertDialog(
            content: Text(w.docSwitchAsk(old)),
            actionsOverflowDirection: VerticalDirection.up,
            actions: [
              RappButton.quiet(key: const Key('doc-switch-no'), label: cancel, onPressed: () => Navigator.pop(c, false)),
              RappButton.primary(key: const Key('doc-switch-yes'), label: w.docSwitchYes, onPressed: () => Navigator.pop(c, true)),
            ],
          ),
        ),
      ) ??
      false;
}

/// One computer that has the same document.
class _There {
  _There(this.id, this.name, this.path, this.at, this.compared, this.differs);

  static _There? of(Object? v) => v is Map && v['id'] is String && v['name'] is String && v['path'] is String
      ? _There(
          v['id'] as String,
          v['name'] as String,
          v['path'] as String,
          v['at'] is int ? v['at'] as int : 0,
          v['parts'] is List ? {'parts': v['parts'], 'sum': v['sum'], 'who': const []} : null,
          switch (v['sum']) {
            {'changed': final int c, 'added': final int a, 'removed': final int r} => c + a + r,
            _ => null,
          },
        )
      : null;

  final String id, name, path;
  final int at;

  /// This phone's text and that one's side by side; null: its text could not be got.
  final Map<String, dynamic>? compared;

  /// In how many places they differ; null: not known.
  final int? differs;
}

/// Looks for the document on the other computers and switches to one (§11.3, §11.4). It gives the new document when that was
/// done, and nothing else.
class DocSwitchPage extends StatefulWidget {
  const DocSwitchPage({super.key, required this.mover, required this.device, required this.compareView, this.me});
  final DocMover mover;

  /// What the computer that cannot be asked is called.
  final String device;
  final CompareView compareView;
  final String? me;

  @override
  State<DocSwitchPage> createState() => _DocSwitchPageState();
}

class _DocSwitchPageState extends State<DocSwitchPage> {
  Map<String, dynamic>? _said;
  var _failed = false, _busy = false;

  @override
  void initState() {
    super.initState();
    unawaited(_look());
  }

  Future<void> _look() async {
    try {
      final m = await widget.mover.where();
      if (mounted) setState(() => _said = m);
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    }
  }

  void _compare(_There d) {
    final compared = d.compared;
    if (compared == null) return;
    final w = context.phoneWords;
    unawaited(Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => DocComparedPage(title: w.docFoundOnPlain(d.name, _when(d.at)), compared: compared, view: widget.compareView, me: widget.me))));
  }

  Future<void> _switch(_There d) async {
    if (_busy || !await askToSwitch(context, widget.device) || !mounted) return;
    final nav = Navigator.of(context), bar = ScaffoldMessenger.of(context), w = context.phoneWords;
    setState(() => _busy = true);
    try {
      final to = await widget.mover.switchTo(d.id, d.path);
      if (nav.mounted) nav.pop(to);
    } catch (_) {
      sayBar(bar, w.docSwitchFailed);
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context), w = context.phoneWords;
    final muted = TextStyle(color: t.muted);
    final said = _said;
    final there = [for (final d in said?['there'] is List ? said!['there'] as List : const []) ?_There.of(d)];
    final unsent = said?['unsent'] is int ? said!['unsent'] as int : 0;
    return DocSubPage(title: w.docUseOther, children: [
      if (_failed)
        Text(w.docWhereFailed, key: const Key('doc-where-failed'), style: muted)
      else if (said == null)
        Text(w.docLooking, key: const Key('doc-where-looking'), style: muted)
      else if (said['home'] is! Map)
        Text(w.docNoHome, key: const Key('doc-where-nohome'), style: muted)
      else if (there.isEmpty)
        Text(w.docFoundNone, key: const Key('doc-where-none'), style: muted),
      for (final d in there)
        Padding(
          padding: const EdgeInsets.only(bottom: 16),
          child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            InkWell(
              key: Key('doc-there-${d.id}'),
              onTap: d.compared == null ? null : () => _compare(d),
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 44),
                child: Row(children: [
                  Expanded(
                    child: Text(
                        d.differs == null ? w.docFoundOnPlain(d.name, _when(d.at)) : w.docFoundOn(d.name, _when(d.at), d.differs!),
                        style: TextStyle(color: t.text)),
                  ),
                  if (d.compared != null) Icon(Icons.chevron_right, size: 20, color: t.muted),
                ]),
              ),
            ),
            if (unsent > 0) Text(w.docUnsentGoes(unsent, d.name), style: muted),
            const SizedBox(height: 8),
            RappButton.primary(
                key: Key('doc-make-main-${d.id}'), label: w.docMakeMain(d.name), onPressed: _busy ? null : () => unawaited(_switch(d))),
          ]),
        ),
    ]);
  }
}

/// What the first device of a document changed since it came here (§11.5): each change can be brought over by itself, as a
/// change of the person here; and the document can be switched back. It gives where it went then.
class DocBehindPage extends StatefulWidget {
  const DocBehindPage(this.work, {super.key, required this.mover, required this.from});
  final DocWork work;
  final DocMover mover;
  final DocSwitched from;

  @override
  State<DocBehindPage> createState() => _DocBehindPageState();
}

class _DocBehindPageState extends State<DocBehindPage> {
  Map<String, dynamic>? _said;
  var _failed = false, _busy = false;

  /// The parts that were brought over.
  final _brought = <int>{};

  @override
  void initState() {
    super.initState();
    unawaited(_look());
  }

  Future<void> _look() async {
    try {
      final m = await widget.mover.behind();
      if (mounted) setState(() => _said = m);
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    }
  }

  Future<void> _bring(int i, Map part) async {
    if (!_brought.add(i)) return;
    setState(() {});
    final edit = {'heading': '${part['heading'] ?? ''}', 'old': part['a'], 'new': part['b'], 'before': '', 'after': ''};
    try {
      await widget.work.send({'kind': 'edit', 'edit': edit});
    } catch (e) {
      if (!mounted) return;
      setState(() => _brought.remove(i));
      sayBar(ScaffoldMessenger.of(context), notKeptWord(context.phoneWords, e));
    }
  }

  Future<void> _back() async {
    if (_busy || !await askToSwitch(context, widget.work.device) || !mounted) return;
    final nav = Navigator.of(context), bar = ScaffoldMessenger.of(context), w = context.phoneWords;
    setState(() => _busy = true);
    try {
      final to = await widget.mover.switchTo(widget.from.id, '');
      if (nav.mounted) nav.pop(to);
    } catch (_) {
      sayBar(bar, w.docSwitchFailed);
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context), w = context.phoneWords;
    final muted = TextStyle(color: t.muted);
    final said = _said;
    final parts = said?['parts'] is List ? said!['parts'] as List : const [];
    final behind = widget.from.behind ?? 0;
    return DocSubPage(
      // The device alone: a whole sentence does not fit a title bar, and goes first below.
      title: widget.from.name,
      foot: Padding(
        padding: const EdgeInsets.all(16),
        child: RappButton.secondary(
            key: const Key('doc-switch-back'), label: w.docSwitchBack(widget.from.name), onPressed: _busy ? null : () => unawaited(_back())),
      ),
      children: [
        Padding(
          padding: const EdgeInsets.only(bottom: 8),
          child: Text(behind > 0 ? w.docBehind(widget.from.name, behind) : w.docSwitchBack(widget.from.name),
              key: const Key('doc-behind-title'), style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
        ),
        if (_failed)
          Text(w.docWhereFailed, key: const Key('doc-behind-failed'), style: muted)
        else if (said == null)
          const LinearProgressIndicator()
        else
          Text(compareSum(w, said), key: const Key('doc-behind-sum'), style: muted),
        for (final (i, p) in parts.indexed)
          if (p is Map && p['do'] != 'same')
            Padding(
              padding: const EdgeInsets.only(top: 16),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                if (p['heading'] case final String h when h.isNotEmpty) Text(h, style: muted),
                if (p['do'] == 'changed' && p['a'] is String)
                  Text(p['a'] as String, style: muted.copyWith(decoration: TextDecoration.lineThrough)),
                if (p['do'] == 'removed' && p['a'] is String)
                  Text(p['a'] as String, style: muted.copyWith(decoration: TextDecoration.lineThrough)),
                if (p['b'] is String) DocQuote(p['b'] as String),
                if (p['do'] == 'changed' && p['a'] is String && p['b'] is String)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: RappButton.secondary(
                        key: Key('doc-bring-$i'),
                        label: w.docBringOver,
                        onPressed: _brought.contains(i) ? null : () => unawaited(_bring(i, p))),
                  ),
              ]),
            ),
      ],
    );
  }
}
