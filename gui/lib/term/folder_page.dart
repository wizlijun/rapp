// A folder written on a terminal screen, opened: what is in it, one level (session-resources spec §19). Tokens only.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/embed/embed_words.dart';
import '../l10n/words.dart';
import '../phone/widgets.dart' show phoneTap, phoneWhen;
import '../ui/controls.dart';
import '../ui/load_row.dart' show memBytes;
import '../ui/tokens.dart';
import 'file_row.dart';
import 'files_api.dart';
import 'open_file.dart';
import 'term_select.dart' show FileTarget;

/// How long the page's own word stands at its bottom.
const _hintFor = Duration(seconds: 5);

/// Why a folder was not listed, in the app's words.
String dirWords(String? why) => switch (why) {
      'unknown op' || 'old version' => embedNow.folderPageOldVersion,
      oldService => embedNow.termSessionPortOldService,
      // The device looked on its screen and in the last 2000 rows of the history (SF-261213-35).
      'not handed over' => embedNow.folderPageNotHanded,
      'needs a person' => embedNow.folderPageNotListed,
      'gone' => embedNow.folderPageGone,
      'denied' => embedNow.folderPageDenied,
      'cannot read' => embedNow.folderPageCannotRead,
      'offline' => embedNow.termSessionPortOffline,
      'no session' => embedNow.termSessionPortTermOver,
      _ => embedNow.folderPageFailed,
    };

/// Shows the page of [folder], whose files [opener] gets, over where it was tapped: on a phone, tablet and computer alike.
/// [phoneEnter], on a phone or tablet only: as in [openTarget]. When a file is opened in an app on its device and the app
/// goes to that session, on a computer too, every folder page this opened is gone first.
Future<void> openFolder(BuildContext context, FileOpener opener, TermFile folder, {void Function(String key)? phoneEnter}) {
  final nav = Navigator.of(context);
  final under = ModalRoute.of(context);
  void entering(String key) {
    // The pages of folders, those deeper down too, are above the one it was tapped on.
    if (under != null && under.isActive) nav.popUntil((r) => r == under);
    phoneEnter?.call(key);
  }

  return nav.push(MaterialPageRoute<void>(
      builder: (_) => FolderPage(opener: opener, folder: folder, phone: phoneEnter != null, entering: entering)));
}

/// What is in [folder], as its device lists it: folders it lets in open on a page of their own, files as in the terminal.
class FolderPage extends StatefulWidget {
  const FolderPage({super.key, required this.opener, required this.folder, this.phone = false, this.entering});

  final FileOpener opener;
  final TermFile folder;

  /// Laid out for a phone or tablet.
  final bool phone;

  /// Told the key of the session the app goes to, for a file opened in an app on its device ([FileOpener.open]).
  final void Function(String key)? entering;

  @override
  State<FolderPage> createState() => _FolderPageState();
}

class _FolderPageState extends State<FolderPage> {
  /// Null while it is asked, or when that failed: then [_failed] says why.
  DirListing? _listing;
  String? _failed;

  /// Counts the asks: only the last one's answer is shown.
  var _asks = 0;

  /// What the page itself says for a while, at its bottom.
  String? _hint;
  Timer? _hintTimer;

  bool get _phone => widget.phone;

  @override
  void initState() {
    super.initState();
    _load();
  }

  @override
  void dispose() {
    _hintTimer?.cancel();
    super.dispose();
  }

  Future<void> _load() async {
    final n = ++_asks;
    setState(() {
      _listing = null;
      _failed = null;
    });
    try {
      final l = await widget.opener.listDir(widget.folder.addr);
      if (mounted && n == _asks) setState(() => _listing = l);
    } catch (e) {
      if (mounted && n == _asks) setState(() => _failed = dirWords(e is FileError ? e.why : null));
    }
  }

  void _say(String words) {
    _hintTimer?.cancel();
    setState(() => _hint = words);
    _hintTimer = Timer(_hintFor, () {
      if (mounted) setState(() => _hint = null);
    });
  }

  void _tap(DirEntry e) {
    if (!e.dir) {
      return openTarget(context, FileTarget(TermFile(addr: e.addr, path: e.path, size: e.size), e.path, inFolder: true),
          widget.opener,
          phoneEnter: widget.entering,
          phone: _phone);
    }
    if (!e.enter) return _say(context.embedWords.folderPageNeverShown);
    unawaited(Navigator.of(context).push(MaterialPageRoute<void>(
        builder: (_) => FolderPage(
            opener: widget.opener,
            folder: TermFile(addr: e.addr, path: e.path, dir: true),
            phone: _phone,
            entering: widget.entering))));
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final tap = _phone ? phoneTap : 40.0;
    final now = DateTime.now();
    String when(int? ms) => ms == null ? '' : phoneWhen(ms ~/ 1000, now);
    Widget row(DirEntry e) => FileRow(
          key: Key('dir-${e.addr}'),
          name: e.name,
          detail: e.dir ? when(e.mtime) : [if (e.size != null) memBytes(e.size!), if (e.mtime != null) when(e.mtime)].join('  '),
          greyed: e.dir && !e.enter,
          phone: _phone,
          onTap: () => _tap(e),
        );
    Widget line(String text, {Key? key, VoidCallback? onTap}) => InkWell(
          key: key,
          onTap: onTap,
          child: Container(
            constraints: BoxConstraints(minHeight: tap, minWidth: double.infinity),
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
            decoration: BoxDecoration(border: Border(top: t.side())),
            alignment: Alignment.centerLeft,
            child: Text(text, style: style?.copyWith(color: t.text)),
          ),
        );
    Widget muted(String text) => Padding(
          padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 12),
          child: Text(text, style: style?.copyWith(color: t.muted)),
        );
    final listing = _listing, failed = _failed, hint = _hint;
    final Widget body;
    if (failed != null) {
      body = ListView(padding: const EdgeInsets.all(16), children: [
        Text(failed, style: style?.copyWith(color: t.text)),
        const SizedBox(height: 12),
        Align(
          alignment: Alignment.centerLeft,
          child: ControlMetrics(
            minHeight: _phone ? phoneTap : null,
            child: RappButton.secondary(
                key: const Key('folder-again'), label: context.embedWords.folderPageTryAgain, onPressed: _load),
          ),
        ),
      ]);
    } else if (listing == null) {
      body = const SizedBox.shrink();
    } else if (listing.entries.isEmpty && listing.more <= 0) {
      body = ListView(children: [muted(context.embedWords.folderPageEmpty)]);
    } else {
      body = ListView(children: [
        for (final e in listing.entries) row(e),
        if (listing.more > 0) muted(context.embedWords.folderPageMore(listing.more)),
      ]);
    }
    return Scaffold(
      backgroundColor: t.bg,
      body: SafeArea(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Container(
              decoration: BoxDecoration(border: Border(bottom: t.side())),
              child: Row(children: [
                InkWell(
                  key: const Key('folder-back'),
                  onTap: () => Navigator.of(context).maybePop(),
                  child: Container(
                    constraints: BoxConstraints(minWidth: tap, minHeight: tap),
                    alignment: Alignment.center,
                    padding: const EdgeInsets.symmetric(horizontal: 16),
                    child: Text(context.embedWords.folderPageBack, style: style?.copyWith(color: t.text)),
                  ),
                ),
                Expanded(
                  child: Padding(
                    padding: const EdgeInsets.fromLTRB(0, 8, 16, 8),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(_name(widget.folder.path), style: style?.copyWith(color: t.text, fontWeight: FontWeight.w600)),
                        if (widget.opener.deviceName.isNotEmpty)
                          Text(widget.opener.deviceName, style: style?.copyWith(color: t.muted)),
                      ],
                    ),
                  ),
                ),
              ]),
            ),
            Expanded(child: body),
            if (hint != null) line(hint, key: const Key('folder-hint')),
            // What the opener tells; a tap stops what it waits for.
            ValueListenableBuilder(
              valueListenable: widget.opener.note,
              builder: (context, text, _) =>
                  text == null ? const SizedBox.shrink() : line(text, key: const Key('folder-note'), onTap: widget.opener.stop),
            ),
          ],
        ),
      ),
    );
  }
}

/// The last part of [path], without the separators it ends in; the path itself when that is all there is (`/`).
String _name(String path) {
  final name = path.replaceFirst(RegExp(r'[/\\]+$'), '').split(RegExp(r'[/\\]')).last;
  return name.isEmpty ? path : name;
}
