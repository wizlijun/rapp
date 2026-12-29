// The reader (built-in browser spec §5.1, §6; reader-toolbar spec §4.3): a Flutter page with the app's bar (DocBar) over the
// app's own web page: a platform view (`rapp/reader`) on a phone or tablet, the same page in macOS's or Windows' web view
// on a computer (desk_reader.dart, SF-261228-01). Dart reads the document, gives it and the
// app's colours to the view when it is made, and opens the page's outline and card panels; the view tells only what the
// person tapped (a file of the directory) or that it cannot be. The card and the outline are DocCompanions', as on the
// Flutter viewer.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart' show defaultTargetPlatform, listEquals;
import 'package:flutter/material.dart';

import '../files/came.dart';
import '../l10n/phone/phone_now.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../platform_caps.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'beside.dart' show NoteHands, isCard;
import 'browser.dart';
import 'copy_page.dart';
import 'doc_actions.dart';
import 'doc_asks.dart';
import 'doc_companions.dart';
import 'doc_edit.dart';
import 'doc_notes.dart';
import 'doc_plain.dart' show wholeFits;
import 'doc_switch.dart';
import 'doc_versions.dart';
import 'doc_work.dart';
import 'live_doc.dart';
import 'desk_reader.dart';
import 'md_view.dart' show copyAt, leadsOut;
import 'share_link.dart' show shareAsLink, shareMenu;
import 'show_copy.dart';
import 'viewer_page.dart' show KeepKeys, ViewerPage, openViewer;
import 'web_page.dart';
import '../ui/alert_marks.dart';
import '../ui/say_bar.dart';

export 'doc_companions.dart' show readCopy;

/// Whether this platform has the reader view; elsewhere the Flutter viewer shows Markdown and text. A computer's is set at
/// start ([startDeskReader]): macOS has it, Windows when WebView2 is there, Linux not.
@visibleForTesting
bool readerHere = Platform.isIOS || Platform.isAndroid;

/// [readerHere], for who tells where a file was shown (rapp-view spec §6).
bool get readerShows => readerHere;

/// Windows without WebView2: the Flutter viewer shows Markdown, and says what it would take to see it all. Tests put their
/// own in.
bool readerNoWebView2 = false;

/// Where a computer's reader is ([DeskReaderHost]); none on a phone or tablet, whose reader is a platform view.
@visibleForTesting
DeskReaderHost readerDesk = DeskReaderHost.none;

/// Has a computer find out whether it has the reader (SF-261228-01). Once, at start.
Future<void> startDeskReader() async {
  if (Platform.isIOS || Platform.isAndroid) return;
  final windows = Platform.isWindows && await webView2There();
  readerDesk = deskReaderHost(defaultTargetPlatform, windows: windows);
  readerHere = readerDesk != DeskReaderHost.none;
  readerNoWebView2 = Platform.isWindows && !windows;
}

/// Makes the reader's platform view with its creation [params]; [created] once it is there. Tests put their own in.
@visibleForTesting
Widget Function(Map<String, Object?> params, VoidCallback created) readerView = (params, created) => readerDesk == DeskReaderHost.none
    ? platformPane('rapp/reader', params, created: created)
    : DeskReaderView(key: ValueKey(params['id']), params: params, created: created, host: readerDesk);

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
    if (!readerHere || !browserHere) {
      // A computer's browser has it: a web page that came from another device runs its scripts, and the system's browser,
      // with its own tabs and downloads, is the one a person uses there (SF-261228-01, the table in its report).
      if (caps.systemOpen) return openBySystem(f.path, channel: channel);
      await openOutside(f.path);
      return;
    }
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
  final shell = channel ?? (readerDesk == DeskReaderHost.none ? mobileChannel : deskReaderChannel);
  return openInBrowser(context, (_) => ReaderPage(f, kind: kind, text: text, channel: shell));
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
    // Diagrams are drawn for a light page or a dark one (gui/pages/src/theme.ts appearance), as the canvas's are.
    'scheme': t.bg.computeLuminance() > 0.5 ? 'light' : 'dark',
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

  /// What more can be done with it than reading (live documents step 2 spec §12); null, or not [DocWork.active]: nothing, and
  /// the page is as it was before there was more.
  DocWork? _work;

  /// Where the document is here, and what its device last said of it, as the page has it.
  late String _copy = widget.file.path;
  DocMore? _more;

  /// The items in the menu over a selection, and the notes, as the shell has them.
  var _menu = const <({String act, String label})>[];
  String? _notes;

  /// The note whose words the person is choosing again.
  String? _hang;

  /// Where the hub says the document is kept now (step 3 spec §12.3).
  StreamSubscription<DocTarget>? _moves;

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
        ..addListener(_stood);
      if (source is DeskSource && source.desk != null) {
        _work = DocWork(source.desk!, device: _live!.device, id: '${f.device} ${f.source}', base: () => _live!.rev)
          ..addListener(_worked);
      }
      if (source is DocMover) _moves = (source as DocMover).moves.listen(_goTo);
    }
  }

  /// Another computer keeps the document now: this page gives way to that one's (step 3 spec §11.4).
  void _goTo(DocTarget to) {
    final open = openLiveDocAt, route = ModalRoute.of(context);
    if (open == null || !mounted) return;
    final nav = Navigator.of(context), root = Navigator.of(context, rootNavigator: true).context;
    // What is over it (its versions, its conflicts) is of the one here: it goes first.
    if (route != null) nav.popUntil((r) => r == route);
    if (!open(root, to.id, to.addr)) return _tell(context.phoneWords.docMovedTo(to.name));
    _live?.stop();
    if (route != null) nav.removeRoute(route);
  }

  /// Whether the person can have another computer keep the document (§11.1): the one it is on cannot be asked, it can put
  /// changes together by sentences, and nobody moved it yet.
  bool get _canSwitch {
    final live = _live, more = _work?.more;
    return live != null &&
        live.offline &&
        widget.file.live is DocMover &&
        openLiveDocAt != null &&
        (_work?.active ?? false) &&
        more != null &&
        more.merge &&
        more.moved == null;
  }

  Future<void> _useOther() async {
    final mover = widget.file.live as DocMover, live = _live!;
    final to = await _over<DocTarget>(DocSwitchPage(mover: mover, device: live.device, compareView: _compareView, me: _work?.desk.me));
    if (to != null) _goTo(to);
  }

  /// What the first computer changed since the document came here, and switching back (§11.5).
  Future<void> _behind() async {
    final work = _work, source = widget.file.live;
    if (work == null || source is! DocMover) return;
    final from = work.more?.switched;
    if (from == null) return;
    final to = await _over<DocTarget>(DocBehindPage(work, mover: source as DocMover, from: from));
    if (to != null) _goTo(to);
  }

  Widget _compareView(BuildContext context, String id, String compare, VoidCallback created) => readerView({
        'id': id,
        'path': widget.file.path,
        'compare': compare,
        'theme': jsonEncode(pageTheme(RappTokens.of(context))),
      }, created);

  void _stood() {
    setState(() {});
    if (_live case final live?) _work?.stood(live: live.live, off: live.offWhy, over: live.over);
  }

  /// The copy at [path] is another one now: the page takes it in place. Throws when it cannot be read.
  void _fresh(String path) {
    _copy = path;
    _take(_read());
    _companions.outdate();
  }

  /// The document as it is to be shown: with what the person wrote and is not sent yet, when there is any.
  String _read() {
    if (_work case DocWork(active: true, more: DocMore(:final view?))) {
      try {
        return readCopy(view);
      } on FileSystemException {
        // The hub takes it away once all is sent.
      }
    }
    return readCopy(_copy);
  }

  void _take(String text) {
    _text = text;
    _outline = _markdown && hasOutline(_text);
    _changedSince = true;
    _update();
  }

  /// The hub said what can be done, or the notes came.
  void _worked() {
    if (!mounted) return;
    final more = _work!.more, had = _more?.view != null;
    if (!identical(more, _more)) {
      _more = more;
      if (more?.view != null || had) {
        try {
          final text = _read();
          if (text != _text) _take(text);
        } on FileSystemException {
          // The page still shows the one before.
        }
      }
    }
    setState(() {});
    _equip();
  }

  /// Gives the shell the menu and the notes, when they are others than it has.
  void _equip() {
    final work = _work;
    if (!_up || work == null || !mounted) return;
    final w = context.phoneWords;
    final can = work.active && work.canWrite;
    if (!can) _hang = null;
    final menu = [
      if (can && _hang != null) (act: 'note', label: w.docHangHere),
      if (can && _hang == null) ...[
        (act: 'note', label: w.docNote),
        (act: 'mark', label: w.docHighlight),
        (act: 'edit', label: w.docEditPara),
      ],
    ];
    if (!listEquals(menu, _menu)) {
      _menu = menu;
      unawaited(_ch.readerMenu(_id, menu).catchError((_) {}));
    }
    if (work.notes == null) return;
    final notes = jsonEncode([if (work.active) for (final n in work.notes!) n.item(w)]);
    if (notes == _notes || (_notes == null && notes == '[]')) return;
    _notes = notes;
    final words = jsonEncode({'answered': w.docAnswered, 'open': w.docWaitsAnswer});
    unawaited(_ch.readerNotes(_id, notes, words).catchError((_) {}));
  }

  /// The person tapped [act] over a selection: [picked] is that, empty when nothing can be done with it.
  Future<void> _picked(String act, Map<String, dynamic> picked) async {
    final work = _work, w = context.phoneWords;
    if (work == null || !work.canWrite) return;
    final nowhere = act == 'edit' ? w.docNoEditHere : w.docNoPlace;
    if (picked.isEmpty) return _tell(nowhere);
    final quote = picked['quote'] as String, para = picked['para'] as Map<String, dynamic>;
    final place = {'quote': quote, 'heading': picked['heading'], 'before': picked['before'], 'after': picked['after']};
    if (act == 'edit') {
      final old = para['old'] as String;
      if (para['long'] == true || 2 * bytesOf(old) > mostEdit) return _tell(w.docParaTooLong);
      if (old.trim().isEmpty) return _tell(nowhere);
      final edit = {'heading': picked['heading'], 'old': old, 'before': para['before'], 'after': para['after']};
      await writeDraft(context, work, DocDraft(act: {'kind': 'edit', 'edit': edit}, base: work.base(), quote: '', was: old));
      return;
    }
    if (quote.isEmpty) return _tell(w.docNoPlace);
    if (quote.runes.length > mostQuote) return _tell(w.docTooLong);
    if (act == 'mark') {
      if (quote.contains('^') || quote.contains('\n')) return _tell(w.docNoHighlight);
      return _keep({'do': 'add', 'kind': 'mark', ...place});
    }
    if (_hang case final key?) {
      setState(() => _hang = null);
      _equip();
      return _keep({'do': 'hang', 'key': key, ...place});
    }
    await writeDraft(context, work, DocDraft(
        act: {'kind': 'note', 'act': {'do': 'add', ...place}}, base: work.base(), quote: quote, choose: true));
  }

  /// Has a section, or all of it ([whole]), written anew (step 3 spec §6.1): the page says what it is in its source.
  Future<void> _editPart({required bool whole}) async {
    final work = _work, w = context.phoneWords;
    if (work == null || !work.canWrite) return;
    final base = work.base();
    final s = await _ch.readerSection(_id, whole: whole).catchError((_) => null);
    if (!mounted) return;
    if (s == null) return _tell(whole ? w.docCannotEditNow : w.docNoSection);
    final old = s['old'] is String ? s['old'] as String : '';
    if (s['long'] == true || 2 * bytesOf(old) > mostEdit) return _tell(whole ? w.docWholeTooLong : w.docSectionTooLong);
    if (old.trim().isEmpty) return _tell(whole ? w.docCannotEditNow : w.docNoSection);
    String said(Object? v) => v is String ? v : '';
    final edit = {'heading': said(s['heading']), 'old': old, 'before': said(s['before']), 'after': said(s['after'])};
    await writeDraft(context, work, DocDraft(
        act: {'kind': 'edit', 'edit': edit}, base: base, quote: '', was: old, title: whole ? w.docEditWhole : w.docEditSection));
  }

  Future<void> _keep(Map<String, dynamic> act) async {
    final w = context.phoneWords;
    try {
      await _work!.note(act);
    } catch (e) {
      _tell(notKeptWord(w, e));
    }
  }

  Future<T?> _over<T>(Widget page) => Navigator.of(context).push(MaterialPageRoute<T>(builder: (_) => page));

  void _line(DocLineTo to) {
    final work = _work;
    if (work == null) return;
    switch (to) {
      case DocLineTo.none:
        break;
      case DocLineTo.asks:
        unawaited(_over<void>(DocAsksPage(work)));
      case DocLineTo.out:
        unawaited(_over<void>(DocOutPage(work)));
      case DocLineTo.draft:
        if (work.draft case final d?) unawaited(writeDraft(context, work, d));
      case DocLineTo.behind:
        unawaited(_behind());
    }
  }

  Future<void> _openNotes() async {
    final work = _work!, beside = widget.file.beside, w = context.phoneWords;
    final hands = beside is NoteHands ? beside as NoteHands : null;
    if (work.notesFailed) unawaited(work.loadNotes());
    final pick = await _over<NotePick>(DocNotesPage(work, hand: hands, onLine: _line));
    if (pick == null || !mounted) return;
    if (pick.hang) {
      setState(() => _hang = pick.key);
      return _equip();
    }
    if (!await _ch.readerGoTo(_id, pick.key).catchError((_) => false)) _tell(w.docNotFound);
  }

  Future<void> _openMenu() async {
    final w = context.phoneWords, media = MediaQuery.of(context), work = _work;
    // Only a device that puts changes together takes more than a paragraph at once (step 3 spec §14.1).
    final parts = work != null && work.canWrite && (work.more?.merge ?? false);
    final pick = await showRappMenu<VoidCallback>(
      context,
      position: RelativeRect.fromLTRB(media.size.width, media.padding.top + topBarHeight, 0, 0),
      items: [
        if (_live case final live? when live.canRefresh)
          RappMenuItem(value: live.refresh, label: w.viewDocRefresh, enabled: !live.refreshing, key: const Key('doc-menu-refresh')),
        if (parts) ...[
          RappMenuItem(value: () => unawaited(_editPart(whole: false)), label: w.docEditSection, key: const Key('doc-menu-edit-section')),
          if (wholeFits(_text))
            RappMenuItem(value: () => unawaited(_editPart(whole: true)), label: w.docEditWhole, key: const Key('doc-menu-edit-whole')),
        ],
        RappMenuItem(value: _versions, label: w.docVersions, key: const Key('doc-menu-versions')),
        if (_companions.canAsk)
          RappMenuItem(value: _companions.ask, label: w.viewDocAskCard, enabled: !_companions.asking, key: const Key('doc-menu-ask-card')),
        if (caps.systemOpen || widget.file.link != null)
          RappMenuItem(value: () => unawaited(_share()), label: w.viewDocShare, key: const Key('doc-menu-share')),
      ],
    );
    if (mounted) pick?.call();
  }

  void _versions() => unawaited(_over<bool>(DocVersionsPage(
        _work!,
        channel: _ch,
        docOf: _docOf,
        read: readCopy,
        now: () => _text,
        view: (context, id, text, created) => readerView({
          'id': id,
          'path': widget.file.path,
          'doc': _docOf(text),
          'theme': jsonEncode(pageTheme(RappTokens.of(context))),
        }, created),
        compareView: _compareView,
      )));

  void _update() {
    _owed = !_up;
    if (!_up) return;
    final words = jsonEncode(updateWords(context.phoneWords));
    unawaited(_ch.readerUpdate(_id, _doc(), words).catchError((_) {}));
  }

  /// The document as the page takes it (gui/pages/src/reader.ts `Doc`).
  String _doc() => _docOf(_text);

  String _docOf(String text) => jsonEncode({
        'kind': _markdown ? 'markdown' : 'text',
        'name': nameOf(widget.file.source),
        'ext': _extOf(nameOf(widget.file.source)),
        'text': text,
        // A card keeps its lines, as on the viewer.
        'lines': isCard(widget.file.source),
      });

  @override
  void dispose() {
    unawaited(_events.cancel());
    unawaited(_moves?.cancel());
    _work?.dispose();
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
    _equip();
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
      case ReaderPicked(:final act, :final picked) when mounted:
        unawaited(_picked(act, picked));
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

  /// A computer has no share sheet: 分享 is 分享外链's alone there (desk-reader).
  Future<void> _share() async {
    if (caps.systemOpen) return shareMenu(context, file: _shareFile, link: widget.file.link);
    if (widget.file.link case final link?) await shareAsLink(context, link);
  }

  /// Has this computer's app for it open the file (desk-reader).
  Future<void> _openOutside() async {
    final told = await openOutside(widget.file.path, words: context.phoneWords);
    if (told != null) _tell(told);
  }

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
    final work = _work, more = work != null && work.active;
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
              if (c.canAsk && !more) DocBarItem(DocAction.askCard, c.asking ? null : c.ask),
              if (live != null && live.canRefresh && !more) DocBarItem(DocAction.refresh, live.refreshing ? null : live.refresh),
              // With more to do than reading, what is seldom wanted is in a menu: a phone's bar holds no more.
              if (more) ...[
                DocBarItem(DocAction.notes, _openNotes, count: work.openNotes),
                DocBarItem(DocAction.more, _openMenu),
              ] else if (caps.systemOpen || widget.file.link != null)
                DocBarItem(DocAction.share, _share),
              // A computer: its own app for the file, as on the Flutter viewer (desk-reader).
              if (!caps.systemOpen) DocBarItem(DocAction.outside, _openOutside),
            ], onDone: () => closeBrowser(context)),
            if (how != null)
              Padding(
                key: const Key('doc-live'),
                padding: EdgeInsets.fromLTRB(16, _canSwitch ? 0 : 8, _canSwitch ? 8 : 16, _canSwitch ? 0 : 8),
                child: Row(children: [
                  Expanded(child: live!.calm ? Text(how, style: style?.copyWith(color: t.muted)) : alertText(context, how, style: style)),
                  if (_canSwitch)
                    RappButton.quiet(
                        key: const Key('doc-use-other'), label: context.phoneWords.docUseOther, onPressed: () => unawaited(_useOther())),
                ]),
              ),
            if (work != null) DocLines(work, onTap: _line),
            if (_hang != null)
              Padding(
                key: const Key('doc-hang'),
                padding: const EdgeInsets.fromLTRB(16, 0, 8, 0),
                child: Row(children: [
                  Expanded(child: Text(context.phoneWords.docHangHint, style: style?.copyWith(color: t.text))),
                  RappButton.quiet(
                      key: const Key('doc-hang-cancel'),
                      label: context.commonWords.cancel,
                      onPressed: () {
                        setState(() => _hang = null);
                        _equip();
                      }),
                ]),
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
