// The reader on a phone or tablet (built-in browser spec §5.1, §6; reader-toolbar spec §4.3): a Flutter page with the app's
// bar (DocBar) over the app's own web page in a platform view (`rapp/reader`). Dart reads the document, gives it and the
// app's colours to the view when it is made, and opens the page's outline and card panels; the view tells only what the
// person tapped (a file of the directory) or that it cannot be. The card and the outline are DocCompanions', as on the
// Flutter viewer.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';

import '../files/came.dart';
import '../l10n/phone/phone_now.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../ui/tokens.dart';
import 'beside.dart' show isCard;
import 'browser.dart';
import 'copy_page.dart';
import 'doc_actions.dart';
import 'doc_companions.dart';
import 'live_doc.dart';
import 'md_view.dart' show copyAt, leadsOut;
import 'share_link.dart' show shareMenu;
import 'show_copy.dart';
import 'viewer_page.dart' show KeepKeys, ViewerPage, openViewer;
import 'web_page.dart';
import '../ui/alert_marks.dart';
import '../ui/say_bar.dart';

export 'doc_companions.dart' show readCopy;

/// Whether this platform has the reader view; elsewhere the Flutter viewer shows Markdown and text.
@visibleForTesting
bool readerHere = Platform.isIOS || Platform.isAndroid;

/// Makes the reader's platform view with its creation [params]; [created] once it is there. Tests put their own in.
@visibleForTesting
Widget Function(Map<String, Object?> params, VoidCallback created) readerView =
    (params, created) => platformPane('rapp/reader', params, created: created);

var _made = 0;

/// The extension of [name], in small letters; '' when it has none.
String _extOf(String name) {
  final dot = name.lastIndexOf('.');
  return dot <= 0 ? '' : name.substring(dot + 1).toLowerCase();
}

/// Shows [f], which is Markdown, a picture, text or a web page ([viewKindOf]), over everything; done when the person leaves
/// it. Markdown and text are the reader's where there is one (built-in browser spec §10, segment 1); pictures, and what the
/// reader cannot show, the Flutter viewer's; a web page a copy page's (§16), or the system's where there is no reader.
Future<void> openView(BuildContext context, ViewFile f, {MobileChannel? channel}) async {
  final kind = shownKindOf(f.path);
  if (kind == ViewKind.html) {
    if (!readerHere) return openBySystem(f.path, channel: channel);
    return openInBrowser(context, (_) => CopyPage(f, channel: channel ?? mobileChannel));
  }
  if (readerHere && (kind == ViewKind.markdown || kind == ViewKind.text)) {
    try {
      return await openReader(context, f, kind, channel: channel);
    } on FileSystemException {
      // The viewer says what is wrong with it.
    }
  }
  if (context.mounted) await openViewer(context, f);
}

/// Shows [f], Markdown or text ([kind]), in the reader, a page of the browser; done when the page leaves. Throws
/// FileSystemException when it cannot be read.
Future<void> openReader(BuildContext context, ViewFile f, ViewKind kind, {MobileChannel? channel}) {
  final text = readCopy(f.path);
  return openInBrowser(context, (_) => ReaderPage(f, kind: kind, text: text, channel: channel ?? mobileChannel));
}

/// Whether [text], Markdown, has at least two headings: an outline worth showing. ATX and setext headings outside fenced
/// code, as the page counts them near enough; the page lists them itself.
bool hasOutline(String text) {
  var count = 0;
  String? fence;
  String? last;
  for (final line in const LineSplitter().convert(text)) {
    final trimmed = line.trimLeft();
    final open = RegExp(r'^(`{3,}|~{3,})').firstMatch(trimmed)?.group(1);
    if (fence != null) {
      if (open != null && open[0] == fence[0] && open.length >= fence.length) fence = null;
    } else if (open != null) {
      fence = open;
    } else if (RegExp(r'^#{1,6}(\s|$)').hasMatch(trimmed) ||
        (last != null && last.trim().isNotEmpty && RegExp(r'^(=+|-+)\s*$').hasMatch(trimmed) && !last.startsWith('#'))) {
      if (++count > 1) return true;
    }
    last = fence == null ? line : null;
  }
  return false;
}

/// The app's colours, for the page (gui/pages/src/reader.ts `Theme`).
Map<String, String> pageTheme(RappTokens t) {
  String hex(Color c) => '#${(c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';
  return {
    'bg': hex(t.bg), 'text': hex(t.text), 'muted': hex(t.muted), 'line': hex(t.line),
    'raise': hex(t.float.first), 'link': hex(t.accent), 'warn': hex(t.warn),
  };
}

class ReaderPage extends StatefulWidget {
  const ReaderPage(this.file, {super.key, required this.kind, required this.text, required this.channel});

  final ViewFile file;
  final ViewKind kind;

  /// The document, read ([readCopy]).
  final String text;
  final MobileChannel channel;

  @override
  State<ReaderPage> createState() => _ReaderPageState();
}

class _ReaderPageState extends State<ReaderPage> {
  final _id = 'r${DateTime.now().microsecondsSinceEpoch}-${_made++}';
  late final _companions = DocCompanions(() => widget.file,
      markdown: _markdown, tell: _tell, words: () => mounted ? context.phoneWords : phoneWordsNow)
    ..addListener(_changed);
  late final StreamSubscription<PageEvent> _events;

  /// The document as the page has it, or is about to.
  late String _text = widget.text;
  late bool _outline = _markdown && hasOutline(_text);

  /// How it goes on changing on its device; null: that is not told.
  LiveDoc? _live;

  /// The document changed before the view was there.
  var _owed = false;

  /// The copy is another one than the page was opened with.
  var _changedSince = false;

  /// The view is there to be told.
  var _up = false;

  /// The view, made once: it is not made again when the page is built again.
  Widget? _view;

  bool get _markdown => widget.kind == ViewKind.markdown;
  MobileChannel get _ch => widget.channel;
  String get _dir => File(widget.file.path).parent.path;

  @override
  void initState() {
    super.initState();
    _events = _ch.pageEvents.where((e) => e.id == _id).listen(_on);
    unawaited(_companions.look());
    if (widget.file.live case final source?) {
      final f = widget.file;
      _live = LiveDoc(source,
          device: f.deviceName.isEmpty ? f.device : f.deviceName, from: () => cameAt(f.path), onFresh: _fresh)
        ..addListener(() => setState(() {}));
    }
  }

  /// The copy at [path] is another one now: the page takes it in place. Throws when it cannot be read.
  void _fresh(String path) {
    _text = readCopy(path);
    _outline = _markdown && hasOutline(_text);
    _changedSince = true;
    _companions.outdate();
    _update();
  }

  void _update() {
    _owed = !_up;
    if (!_up) return;
    final words = jsonEncode(updateWords(context.phoneWords));
    unawaited(_ch.readerUpdate(_id, _doc(), words).catchError((_) {}));
  }

  /// The document as the page takes it (gui/pages/src/reader.ts `Doc`).
  String _doc() => jsonEncode({
        'kind': _markdown ? 'markdown' : 'text',
        'name': nameOf(widget.file.source),
        'ext': _extOf(nameOf(widget.file.source)),
        'text': _text,
        // A card keeps its lines, as on the viewer.
        'lines': isCard(widget.file.source),
      });

  @override
  void dispose() {
    unawaited(_events.cancel());
    _live?.dispose();
    _companions.dispose();
    super.dispose();
  }

  void _changed() {
    if (!mounted) return;
    setState(() {});
    _beside();
  }

  /// Tells the page what there is beside the document.
  void _beside() {
    if (!_up) return;
    Map<String, Object?>? of(Companion? c) => c == null ? null : {'text': c.text, 'old': c.old, 'lines': c.lines};
    final c = _companions;
    unawaited(_ch.readerBeside(_id, jsonEncode({'card': of(c.card), 'toc': of(c.toc)})).catchError((_) {}));
  }

  void _created() {
    _up = true;
    _beside();
    if (_owed && mounted) _update();
  }

  void _panel(String name) => unawaited(_ch.readerPanel(_id, name).catchError((_) {}));

  void _tell(String text) {
    if (mounted) sayBar(ScaffoldMessenger.of(context), text);
  }

  void _on(PageEvent e) {
    switch (e) {
      case ReaderOpen(:final rel):
        unawaited(_follow(rel));
      case PageUrl(:final url) when mounted:
        final f = widget.file;
        unawaited(openLink(context, url, device: f.deviceName, deviceId: f.device, channel: _ch));
      case ReaderFailed():
        _live?.stop();
        // This page gives way where it stands, which need not be on top: a reader opened from it may be.
        final route = mounted ? ModalRoute.of(context) : null;
        if (route != null && route.isActive) {
          BrowserStack.of(Navigator.of(context)).replace(route, (_) => ViewerPage(_fileNow()));
        }
      case _:
        break;
    }
  }

  /// The file for the viewer, which does not follow it: after a change the note says from when the copy is now.
  ViewFile _fileNow() {
    final f = widget.file;
    if (!_changedSince) return f;
    final note = gotWords(cameAt(f.path), words: mounted ? context.phoneWords : null);
    return ViewFile(
        path: f.path, source: f.source, device: f.device, deviceName: f.deviceName, staleLine: note, beside: f.beside, link: f.link);
  }

  Future<void> _share() => shareMenu(context, file: _shareFile, link: widget.file.link);

  Future<void> _shareFile() async {
    try {
      await _ch.share(widget.file.path);
    } catch (_) {
      if (mounted) _tell(context.phoneWords.viewNotShared);
    }
  }

  /// A copy beside this one, on a page over this one ([openView]), or as [showCopy] has it.
  Future<void> _follow(String rel) async {
    final f = widget.file;
    final w = mounted ? context.phoneWords : phoneWordsNow;
    final to = copyAt(_dir, rel);
    if (to == null) return _tell(leadsOut(_dir, rel) ? w.viewLinkLeadsOut : w.viewLinkNotFetched);
    final source = f.source, sep = source.contains('/') ? '/' : r'\';
    final there = source.substring(0, source.length - nameOf(source).length) + to.below.join(sep);
    // It need not be from the same time as this one.
    final next = ViewFile(
      path: to.path,
      source: there,
      device: f.device,
      deviceName: f.deviceName,
      staleLine: f.staleLine == null ? null : gotWords(cameAt(to.path), words: w),
      link: f.link?.withPath(there),
    );
    try {
      await showCopy(next, view: (n) async {
        if (mounted) await openView(context, n, channel: _ch);
      });
    } catch (_) {
      _tell(w.viewNotOpened);
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final c = _companions, card = c.card, said = c.said, live = _live, how = live?.line(context.phoneWords);
    final stale = live != null && live.failed
        ? gotWords(cameAt(widget.file.path), words: context.phoneWords)
        : how != null || (live?.current ?? false)
            ? null
            : widget.file.staleLine;
    final view = _view ??= readerView({
      'id': _id,
      'path': widget.file.path,
      'doc': _doc(),
      'theme': jsonEncode(pageTheme(t)),
    }, _created);
    return Scaffold(
      backgroundColor: t.bg,
      body: KeepKeys(
        child: SafeArea(
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            DocBar(title: nameOf(widget.file.source), onBack: () => Navigator.of(context).maybePop(), items: [
              if (c.toc != null || _outline) DocBarItem(DocAction.outline, () => _panel('outline')),
              if (card != null) DocBarItem(DocAction.card, () => _panel('card')),
              if (c.canAsk) DocBarItem(DocAction.askCard, c.asking ? null : c.ask),
              if (live != null && live.canRefresh) DocBarItem(DocAction.refresh, live.refreshing ? null : live.refresh),
              DocBarItem(DocAction.share, _share),
            ], onDone: () => closeBrowser(context)),
            if (how != null)
              Padding(
                key: const Key('doc-live'),
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
                child: live!.calm ? Text(how, style: style?.copyWith(color: t.muted)) : alertText(context, how, style: style),
              ),
            if (stale != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
                child: alertText(context, stale, style: style),
              ),
            if (said != null && card == null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
                child: Text(said, key: const Key('doc-said'), style: style?.copyWith(color: t.muted)),
              ),
            Expanded(child: view),
          ]),
        ),
      ),
    );
  }
}
