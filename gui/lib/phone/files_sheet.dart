/// The files a session handed over, listed from a card on the home page (session-resources spec §14). Tokens only.
library;

import 'package:flutter/material.dart';

import '../term/files_api.dart';
import '../term/open_file.dart' show FileOpener, openTarget;
import '../term/term_select.dart' show FileTarget;
import '../ui/load_row.dart' show memBytes;
import '../ui/main_state.dart';
import '../ui/tokens.dart';
import 'widgets.dart';

/// Lists what programs of session [term] on [device] handed over, newest first; a tap on one opens it. [enter] goes into
/// the session with this key, which is being opened for a file that the device opened itself; the sheet is gone then.
/// Closing the sheet stops what it still waits for, a file or the device.
Future<void> showFilesSheet(BuildContext context,
    {required MainState state, required String device, required String term, required void Function(String key) enter}) async {
  await showModalBottomSheet<void>(
    context: context,
    isScrollControlled: true,
    backgroundColor: RappTokens.of(context).float.first,
    elevation: 0,
    builder: (_) => _FilesSheet(state: state, device: device, term: term, enter: enter),
  );
  state.fileOpenerFor(device, term)?.stop();
}

class _FilesSheet extends StatefulWidget {
  const _FilesSheet({required this.state, required this.device, required this.term, required this.enter});
  final MainState state;
  final String device, term;
  final void Function(String key) enter;

  @override
  State<_FilesSheet> createState() => _FilesSheetState();
}

class _FilesSheetState extends State<_FilesSheet> {
  /// Null while it is asked; empty and failed are told apart by [_failed].
  List<TermFile>? _files;
  var _failed = false;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _files = null;
      _failed = false;
    });
    try {
      final opener = widget.state.fileOpenerFor(widget.device, widget.term);
      if (opener == null) throw const FileError('offline');
      // Null: the device is too old to say what it has.
      final list = await opener.list() ?? (throw const FileError('old'));
      if (!mounted) return;
      final said = [for (final f in list.items) if (f.how == 'said' && !f.own) f];
      said.sort((a, b) => (b.at ?? 0).compareTo(a.at ?? 0));
      setState(() => _files = said);
    } catch (_) {
      if (mounted) setState(() => _failed = true);
    }
  }

  void _open(TermFile f, FileOpener opener) => openTarget(context, FileTarget(f, f.path), opener, phoneEnter: (key) {
        if (!mounted) return;
        Navigator.pop(context);
        widget.enter(key);
      });

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final opener = widget.state.fileOpenerFor(widget.device, widget.term);
    final files = _files;
    final now = DateTime.now();
    Widget row(TermFile f) => InkWell(
          key: Key('file-${f.addr}'),
          onTap: opener == null ? null : () => _open(f, opener),
          child: Container(
            constraints: const BoxConstraints(minHeight: phoneTap),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
            alignment: Alignment.centerLeft,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(f.path.split(RegExp(r'[/\\]')).last, style: style?.copyWith(color: t.text)),
                Text(
                  [
                    if (f.size != null) memBytes(f.size!),
                    if (f.at != null) phoneWhen(f.at! ~/ 1000, now),
                  ].join('  '),
                  style: style?.copyWith(color: t.muted),
                ),
              ],
            ),
          ),
        );
    // What the opener tells, at the bottom edge; a tap stops what it waits for.
    Widget note(FileOpener opener) => ValueListenableBuilder(
          valueListenable: opener.note,
          builder: (context, text, _) => text == null
              ? const SizedBox.shrink()
              : InkWell(
                  key: const Key('files-note'),
                  onTap: opener.stop,
                  child: Container(
                    constraints: const BoxConstraints(minHeight: phoneTap, minWidth: double.infinity),
                    padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                    decoration: BoxDecoration(border: Border(top: BorderSide(color: t.line))),
                    alignment: Alignment.centerLeft,
                    child: Text(text, style: style?.copyWith(color: t.text)),
                  ),
                ),
        );
    return SafeArea(
      child: DecoratedBox(
        decoration: t.floatBox().copyWith(border: Border(top: BorderSide(color: t.line)), borderRadius: BorderRadius.zero),
        child: ConstrainedBox(
          constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.7),
          child: _failed
              ? Padding(
                  padding: const EdgeInsets.all(16),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      Text('没有取到清单', style: style?.copyWith(color: t.text)),
                      const SizedBox(height: 12),
                      PhoneButton(label: '再试一次', onPressed: _load),
                    ],
                  ),
                )
              : files == null
                  ? const SizedBox(height: phoneTap)
                  : Column(mainAxisSize: MainAxisSize.min, children: [
                      if (files.isEmpty)
                        Container(
                          constraints: const BoxConstraints(minHeight: phoneTap),
                          padding: const EdgeInsets.symmetric(horizontal: 16),
                          alignment: Alignment.centerLeft,
                          child: Text('清单里没有文件了', style: style?.copyWith(color: t.muted)),
                        ),
                      Flexible(child: ListView(shrinkWrap: true, children: [for (final f in files) row(f)])),
                      if (opener != null) note(opener),
                    ]),
        ),
      ),
    );
  }
}
