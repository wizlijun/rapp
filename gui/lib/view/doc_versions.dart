// The versions of a document that its device keeps (live documents step 2 spec §8): who changed it when, one of them as it was,
// what changed since, and the way back to it.
import 'dart:async';
import 'dart:convert';

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';

import '../canvas/canvas_controller.dart' show canvasTime;
import '../l10n/phone/phone_l10n.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../phone/hold_button.dart';
import '../ui/controls.dart';
import '../ui/say_bar.dart';
import '../ui/tokens.dart';
import 'doc_work.dart';
import 'live_doc.dart' show updateWords;

String? _word(Object? v) => v is String && v.isNotEmpty ? v : null;

/// What the tools that hand documents over are called (`by` of `rapp doc put`: step 3 spec §8.3).
const _tools = {'claude': 'Claude Code', 'codex': 'Codex', 'gemini': 'Gemini CLI', 'opencode': 'OpenCode', 'cursor': 'Cursor'};

/// One line of the log of a document (spec §13.1 `doc_log`; step 3 spec §8: [term], [from], [parts], [more]).
class DocVersion {
  const DocVersion(
      {required this.n, required this.rev, required this.at, required this.how, this.by, this.term, this.from, this.parts = const [], this.more = 0});

  static DocVersion? fromJson(Object? v) => v is Map && v['rev'] is String && v['n'] is int
      ? DocVersion(
          n: v['n'] as int,
          rev: v['rev'] as String,
          at: v['at'] is int ? v['at'] as int : 0,
          how: '${v['how'] ?? ''}',
          by: _word(v['by']),
          term: _word(v['term']),
          from: _word(v['from']),
          parts: [
            for (final p in v['parts'] is List ? v['parts'] as List : const [])
              if (p is Map) p['heading'] is String ? p['heading'] as String : '',
          ],
          more: v['more'] is int && (v['more'] as int) > 0 ? v['more'] as int : 0)
      : null;

  final int n, at;
  final String rev, how;
  final String? by;

  /// The terminal it came from, the computer it came from; null: not known, or none.
  final String? term, from;

  /// The headings of the parts it changed, the first few ('' for what is before the first heading), and how many more.
  final List<String> parts;
  final int more;

  /// Who made it: [me] is this phone or tablet.
  String who(PhoneL10n w, String? me) => whoOf(w, me, by: by, how: how, term: term, from: from);

  /// Who made a version: `你`, a device, a tool with where it ran, `自动补回`, or nobody known.
  static String whoOf(PhoneL10n w, String? me, {String? by, String how = '', String? term, String? from}) {
    if (by == 'rApp') return w.docByRApp;
    final where = [?term, ?from].join(' · ');
    final name = by == null
        ? w.docOnComputer
        : where.isNotEmpty
            ? w.docByTool(how == 'cli' ? _tools[by.toLowerCase()] ?? by : by, where)
            : (by == me && how != 'cli' ? w.docYou : by);
    return how == 'restore' && by != null ? w.docWentBack(name) : name;
  }

  /// Who made it and what they changed (step 3 spec §8.3); only who, when that is not known.
  String line(PhoneL10n w, String? me) {
    final first = parts.firstOrNull;
    if (first == null || how == 'restore') return who(w, me);
    final section = first.isEmpty ? w.docTopPart : first, others = parts.length - 1 + more;
    if (by == 'rApp') return w.docVersionPutBack(section);
    if (by == null) return others > 0 ? w.docVersionOnComputer(section, others) : w.docVersionOnComputerOne(section);
    final name = spacedName(w, who(w, me));
    return others > 0 ? w.docVersionLine(name, section, others) : w.docVersionLineOne(name, section);
  }

  /// In Chinese and Japanese a name is followed by a space only when it ends in a Latin letter or a digit: 「iPad 改了」,
  /// 「你改了」, 「Claude Code（rapp-3）改了」.
  static String spacedName(PhoneL10n w, String name) =>
      !w.localeName.startsWith('en') && RegExp(r'[A-Za-z0-9]$').hasMatch(name) ? '$name ' : name;

  String get time => canvasTime(at ~/ 1000, clock.now());
}

/// Shows the text of a version, and then what it became, in place: the reader's page (reader.dart).
typedef VersionView = Widget Function(BuildContext context, String id, String text, VoidCallback created);

/// Shows two versions compared (C group contract §2.3: [compare] is the JSON of `parts`, `who` and `words`), read only.
typedef CompareView = Widget Function(BuildContext context, String id, String compare, VoidCallback created);

/// Every version, the newest first; true when the person went back to one.
class DocVersionsPage extends StatefulWidget {
  const DocVersionsPage(this.work,
      {super.key, required this.view, required this.docOf, required this.read, required this.now, required this.channel, this.compareView});
  final DocWork work;
  final VersionView view;

  /// Where two versions are compared; null: they are not (step 2).
  final CompareView? compareView;

  /// A text as the page takes it; the text at a path here; the text of the document as it is now.
  final String Function(String text) docOf;
  final String Function(String path) read;
  final String Function() now;
  final MobileChannel channel;

  @override
  State<DocVersionsPage> createState() => _DocVersionsPageState();
}

class _DocVersionsPageState extends State<DocVersionsPage> {
  List<DocVersion>? _rows;
  var _failed = false;

  /// The one looked at last: another is compared with it.
  DocVersion? _picked;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final m = await widget.work.desk.read('log');
      final rows = [for (final r in m['rows'] is List ? m['rows'] as List : const []) ?DocVersion.fromJson(r)];
      if (mounted) setState(() => _rows = rows);
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    }
  }

  Future<void> _open(DocVersion v) async {
    final nav = Navigator.of(context), bar = ScaffoldMessenger.of(context), w = context.phoneWords;
    final String text;
    try {
      text = widget.read('${(await widget.work.desk.read('version', rev: v.rev))['path']}');
    } catch (_) {
      sayBar(bar, w.docNotLoaded(widget.work.device));
      return;
    }
    if (!mounted) return;
    setState(() => _picked = v);
    final back = await nav.push(MaterialPageRoute<bool>(builder: (_) => DocVersionPage(widget, v, text, compare: _compare)));
    if (back == true && nav.mounted) nav.pop(true);
  }

  /// Compares [a] with [b], the newer one; null: with the copy here.
  Future<void> _compare(BuildContext context, DocVersion a, DocVersion? b) => compareVersions(context, widget, a, b);

  /// The menu of a long press on [v]: compare it with the one looked at last, or with now.
  Future<void> _menu(BuildContext context, DocVersion v, bool newest) async {
    final box = context.findRenderObject() as RenderBox?, w = context.phoneWords;
    final at = box == null ? Offset.zero : box.localToGlobal(box.size.centerLeft(Offset.zero));
    final picked = _picked;
    final screen = MediaQuery.sizeOf(context);
    final pick = await showRappMenu<VoidCallback>(
      context,
      position: RelativeRect.fromLTRB(at.dx + 48, at.dy, screen.width - at.dx - 48, screen.height - at.dy),
      items: [
        if (picked != null && picked.rev != v.rev)
          RappMenuItem(
              value: () => unawaited(picked.n < v.n ? _compare(context, picked, v) : _compare(context, v, picked)),
              label: w.docCompareThis,
              key: const Key('doc-version-compare-this')),
        if (!newest)
          RappMenuItem(value: () => unawaited(_compare(context, v, null)), label: w.docCompareNow, key: const Key('doc-version-compare-now')),
      ],
    );
    if (mounted) pick?.call();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final rows = _rows;
    return DocSubPage(title: w.docVersions, children: [
      if (_failed) Text(w.docNotLoaded(widget.work.device), key: const Key('doc-versions-failed'), style: TextStyle(color: t.muted)),
      if (rows != null && rows.length < 2) Text(w.docVersionsNone, key: const Key('doc-versions-none'), style: TextStyle(color: t.muted)),
      for (final (i, v) in (rows ?? const <DocVersion>[]).indexed)
        Builder(builder: (row) => InkWell(
          key: Key('doc-version-${v.n}'),
          onTap: i == 0 ? null : () => unawaited(_open(v)),
          onLongPress: widget.compareView == null || (i == 0 && _picked == null) ? null : () => unawaited(_menu(row, v, i == 0)),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 48),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 8),
              child: Row(children: [
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    // What the newest one is goes beside its time: the line below has the whole width.
                    Row(children: [
                      Expanded(child: Text(v.time, style: TextStyle(color: t.text))),
                      if (i == 0) Text(w.docNow, style: small),
                    ]),
                    Text(v.line(w, widget.work.desk.me), style: small),
                  ]),
                ),
                if (i != 0) Icon(Icons.chevron_right, size: 20, color: t.muted),
              ]),
            ),
          ),
        )),
    ]);
  }
}

var _shown = 0;

/// One version, as the document was then.
class DocVersionPage extends StatefulWidget {
  const DocVersionPage(this.of, this.version, this.text, {super.key, this.compare});
  final DocVersionsPage of;
  final DocVersion version;
  final String text;

  /// Compares two versions, the second null for now; null: they are not compared.
  final Future<void> Function(BuildContext context, DocVersion a, DocVersion? b)? compare;

  @override
  State<DocVersionPage> createState() => _DocVersionPageState();
}

class _DocVersionPageState extends State<DocVersionPage> {
  final _id = 'v${DateTime.now().microsecondsSinceEpoch}-${_shown++}';
  Widget? _view;
  var _up = false, _compared = false, _busy = false;

  /// The page becomes what the document is now, which marks what is new.
  void _compare() {
    setState(() => _compared = true);
    final of = widget.of, words = jsonEncode(updateWords(context.phoneWords));
    unawaited(of.channel.readerUpdate(_id, of.docOf(of.now()), words).catchError((_) {}));
  }

  Future<void> _restore() async {
    final bar = ScaffoldMessenger.of(context), w = context.phoneWords;
    setState(() => _busy = true);
    try {
      await widget.of.work.send({'kind': 'restore', 'rev': widget.version.rev});
    } catch (e) {
      sayBar(bar, notKeptWord(w, e));
      if (mounted) setState(() => _busy = false);
      return;
    }
    if (mounted) Navigator.of(context).pop(true);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final view = _view ??= widget.of.view(context, _id, widget.text, () {
      if (mounted) setState(() => _up = true);
    });
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(
        backgroundColor: t.bg,
        foregroundColor: t.text,
        title: Text(_compared ? w.docSince(widget.version.time) : '${widget.version.time} · ${widget.version.who(w, widget.of.work.desk.me)}',
            key: const Key('doc-version-title'), style: TextStyle(color: t.text)),
      ),
      body: SafeArea(
        top: false,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Expanded(child: view),
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
              RappButton.secondary(
                  key: const Key('doc-version-compare'), label: w.docCompare, onPressed: _up && !_compared ? _compare : null),
              if (widget.compare case final compare? when widget.of.compareView != null) ...[
                const SizedBox(height: 8),
                RappButton.secondary(
                    key: const Key('doc-version-compare-now'),
                    label: w.docCompareNow,
                    onPressed: () => unawaited(compare(context, widget.version, null))),
              ],
              if (widget.of.work.canWrite) ...[
                const SizedBox(height: 8),
                PhoneHoldButton(
                    key: const Key('doc-version-restore'),
                    label: w.docRestoreAt(widget.version.time),
                    armKey: widget.version.rev,
                    risky: true,
                    onSend: _busy ? null : () => unawaited(_restore())),
              ],
            ]),
          ),
        ]),
      ),
    );
  }
}

/// Compares the version [a] with [b], or with the copy here when [b] is null (step 3 spec §9.2), on a page over [context]'s.
/// Says so when its device cannot.
Future<void> compareVersions(BuildContext context, DocVersionsPage of, DocVersion a, DocVersion? b) async {
  final nav = Navigator.of(context), bar = ScaffoldMessenger.of(context), w = context.phoneWords;
  final Map<String, dynamic> m;
  try {
    m = await of.work.desk.compare(a.rev, b?.rev ?? '');
  } catch (_) {
    sayBar(bar, w.docNotLoaded(of.work.device));
    return;
  }
  if (!nav.mounted) return;
  await nav.push(MaterialPageRoute<void>(builder: (_) => DocComparePage(of, a, b, m)));
}

/// Two versions compared: how many places changed, and each change on the reader's page, with who made it.
class DocComparePage extends StatefulWidget {
  const DocComparePage(this.of, this.a, this.b, this.compared, {super.key});
  final DocVersionsPage of;
  final DocVersion a;
  final DocVersion? b;

  /// What its device said (C group contract §1.3): `parts`, `sum`, `who`.
  final Map<String, dynamic> compared;

  @override
  State<DocComparePage> createState() => _DocComparePageState();
}

class _DocComparePageState extends State<DocComparePage> {
  @override
  Widget build(BuildContext context) {
    final w = context.phoneWords, b = widget.b;
    return DocComparedPage(
      title: b == null ? w.docCompareNowTitle(widget.a.n) : w.docCompareTwoTitle(widget.a.n, b.n),
      compared: widget.compared,
      view: widget.of.compareView!,
      me: widget.of.work.desk.me,
    );
  }
}

/// Two texts compared on the reader's page (step 3 spec §9.2): two versions, or this phone's and another computer's (§11.3).
/// How many places changed stands over it; [foot] under it.
class DocComparedPage extends StatefulWidget {
  const DocComparedPage({super.key, required this.title, required this.compared, required this.view, this.me, this.foot});
  final String title;

  /// `parts`, `sum` and `who` (C group contract §1.3).
  final Map<String, dynamic> compared;
  final CompareView view;

  /// What this phone is called in the versions.
  final String? me;
  final Widget? foot;

  @override
  State<DocComparedPage> createState() => _DocComparedPageState();
}

class _DocComparedPageState extends State<DocComparedPage> {
  final _id = 'c${DateTime.now().microsecondsSinceEpoch}-${_shown++}';
  Widget? _view;

  /// What the page is given (C group contract §2.3), in [w]'s language.
  String _compare(PhoneL10n w) {
    final c = widget.compared, me = widget.me;
    return jsonEncode({
      'parts': c['parts'] is List ? c['parts'] : const [],
      'who': [
        for (final x in c['who'] is List ? c['who'] as List : const [])
          if (x is Map && x['part'] is int && x['n'] is int)
            {
              'part': x['part'],
              'label': w.docVersionOf(x['n'] as int,
                  DocVersion.whoOf(w, me, by: _word(x['by']), how: '${x['how'] ?? ''}', term: _word(x['term']), from: _word(x['from']))),
            },
      ],
      'words': {'unchanged': w.docUnchanged('{n}')},
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final view = _view ??= widget.view(context, _id, _compare(w), () {});
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(
        backgroundColor: t.bg,
        foregroundColor: t.text,
        title: Text(widget.title, key: const Key('doc-compare-title'), style: TextStyle(color: t.text)),
      ),
      body: SafeArea(
        top: false,
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
            child: Text(compareSum(w, widget.compared), key: const Key('doc-compare-sum'), style: TextStyle(color: t.muted)),
          ),
          Expanded(child: view),
          ?widget.foot,
        ]),
      ),
    );
  }
}

/// How many places changed, were added, were taken out, as [compared] (`sum`) says.
String compareSum(PhoneL10n w, Map<String, dynamic> compared) {
  final sum = compared['sum'] is Map ? compared['sum'] as Map : const {};
  int count(String k) => sum[k] is int ? sum[k] as int : 0;
  final said = [
    if (count('changed') > 0) w.docSumChanged(count('changed')),
    if (count('added') > 0) w.docSumAdded(count('added')),
    if (count('removed') > 0) w.docSumRemoved(count('removed')),
  ];
  return said.isEmpty ? w.docSumSame : said.join(' · ');
}
