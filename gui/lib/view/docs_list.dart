// The documents that programs on a device handed over for good (`rapp doc open`, live documents step 2 spec §5.3): they open
// also when the terminal they came from has ended.
import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';

import '../canvas/canvas_controller.dart' show canvasTime;
import '../hub_client.dart';
import '../l10n/words.dart';
import '../platform_caps.dart';
import '../term/files_api.dart';
import '../term/open_file.dart';
import '../term/term_select.dart' show FileTarget;
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import 'doc_work.dart';
import 'show_copy.dart' show nameOf;

/// Whether the documents of device [id] can be listed here: its component is on and knows of them, and this is a phone or
/// tablet, which shows a document itself.
bool listsDocuments(MainState state, String id) =>
    !caps.hasService &&
    (state.hub?.components[id]?.any((c) =>
            c['id'] == 'docs' && c['on'] == true && c['config_version'] is int && (c['config_version'] as int) > 0) ??
        false);

Future<void> openDocumentsPage(BuildContext context, MainState state, String device) {
  final hub = state.hub;
  if (hub == null) return Future.value();
  return Navigator.of(context).push(MaterialPageRoute<void>(
      builder: (_) => DocumentsPage(
          device: state.deviceName(device),
          load: () async => [for (final d in (await hub.docRead(device, 'list'))['docs'] as List? ?? const []) ?OpenDocument.fromJson(d)],
          open: (c, d) {
            final opener = state.fileOpenerFor(device, d.term);
            if (opener == null) return;
            openTarget(c, FileTarget(TermFile(addr: d.addr, path: d.path), d.path, inFolder: true), opener, phone: true);
          })));
}

class OpenDocument {
  const OpenDocument({required this.addr, required this.path, required this.term, this.title = '', this.at});

  static OpenDocument? fromJson(Object? v) => v is Map && v['addr'] is String && v['path'] is String
      ? OpenDocument(
          addr: v['addr'] as String,
          path: v['path'] as String,
          term: _termOf(v['addr'] as String),
          title: v['title'] is String ? v['title'] as String : '',
          at: v['at'] is int ? v['at'] as int : null)
      : null;

  /// The session in `rapp://device/session/path`.
  static String _termOf(String addr) {
    final parts = addr.replaceFirst('rapp://', '').split('/');
    if (parts.length < 2) return '';
    try {
      return Uri.decodeComponent(parts[1]);
    } on ArgumentError {
      return parts[1];
    }
  }

  final String addr, path, term, title;

  /// When it was last changed (Unix ms).
  final int? at;
}

class DocumentsPage extends StatefulWidget {
  const DocumentsPage({super.key, required this.device, required this.load, required this.open});
  final String device;
  final Future<List<OpenDocument>> Function() load;
  final void Function(BuildContext context, OpenDocument d) open;

  @override
  State<DocumentsPage> createState() => _DocumentsPageState();
}

class _DocumentsPageState extends State<DocumentsPage> {
  List<OpenDocument>? _docs;
  var _failed = false;

  @override
  void initState() {
    super.initState();
    unawaited(_load());
  }

  Future<void> _load() async {
    try {
      final docs = await widget.load();
      if (mounted) setState(() => _docs = docs);
    } on HubException {
      if (mounted) setState(() => _failed = true);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final docs = _docs;
    return DocSubPage(title: w.docListTitle, children: [
      if (_failed) Text(w.docNotLoaded(widget.device), key: const Key('documents-failed'), style: TextStyle(color: t.muted)),
      if (docs != null && docs.isEmpty) Text(w.docListEmpty(widget.device), key: const Key('documents-none'), style: TextStyle(color: t.muted)),
      for (final d in docs ?? const <OpenDocument>[])
        InkWell(
          key: Key('document-${d.path}'),
          onTap: () => widget.open(context, d),
          child: ConstrainedBox(
            constraints: const BoxConstraints(minHeight: 56),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 8),
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(d.title.isEmpty ? nameOf(d.path) : d.title, style: TextStyle(color: t.text)),
                // The end of a path may be cut off: its name stands first.
                Text([if (d.at case final at?) canvasTime(at ~/ 1000, clock.now()), if (d.title.isNotEmpty) nameOf(d.path), d.path].join(' · '),
                    maxLines: 1, overflow: TextOverflow.ellipsis, style: small),
              ]),
            ),
          ),
        ),
    ]);
  }
}
