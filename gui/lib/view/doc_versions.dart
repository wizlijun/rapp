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

/// One line of the log of a document (spec §13.1 `doc_log`).
class DocVersion {
  const DocVersion({required this.n, required this.rev, required this.at, required this.how, this.by});

  static DocVersion? fromJson(Object? v) => v is Map && v['rev'] is String && v['n'] is int
      ? DocVersion(
          n: v['n'] as int,
          rev: v['rev'] as String,
          at: v['at'] is int ? v['at'] as int : 0,
          how: '${v['how'] ?? ''}',
          by: v['by'] is String && (v['by'] as String).isNotEmpty ? v['by'] as String : null)
      : null;

  final int n, at;
  final String rev, how;
  final String? by;

  /// Who made it: [me] is this phone or tablet.
  String who(PhoneL10n w, String? me) {
    final by = this.by;
    final name = by == null ? w.docOnComputer : (by == me && how != 'cli' ? w.docYou : by);
    return how == 'restore' && by != null ? w.docWentBack(name) : name;
  }

  String get time => canvasTime(at ~/ 1000, clock.now());
}

/// Shows the text of a version, and then what it became, in place: the reader's page (reader.dart).
typedef VersionView = Widget Function(BuildContext context, String id, String text, VoidCallback created);

/// Every version, the newest first; true when the person went back to one.
class DocVersionsPage extends StatefulWidget {
  const DocVersionsPage(this.work, {super.key, required this.view, required this.docOf, required this.read, required this.now, required this.channel});
  final DocWork work;
  final VersionView view;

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
    final back = await nav.push(MaterialPageRoute<bool>(builder: (_) => DocVersionPage(widget, v, text)));
    if (back == true && nav.mounted) nav.pop(true);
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
        InkWell(
          key: Key('doc-version-${v.n}'),
          onTap: i == 0 ? null : () => unawaited(_open(v)),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 48),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 8),
              child: Row(children: [
                Expanded(
                  child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                    Text(v.time, style: TextStyle(color: t.text)),
                    Text(v.who(w, widget.work.desk.me), style: small),
                  ]),
                ),
                i == 0 ? Text(w.docNow, style: small) : Icon(Icons.chevron_right, size: 20, color: t.muted),
              ]),
            ),
          ),
        ),
    ]);
  }
}

var _shown = 0;

/// One version, as the document was then.
class DocVersionPage extends StatefulWidget {
  const DocVersionPage(this.of, this.version, this.text, {super.key});
  final DocVersionsPage of;
  final DocVersion version;
  final String text;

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
