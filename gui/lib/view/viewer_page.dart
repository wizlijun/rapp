// The app's own page for a file that came from another device, on a phone or tablet: Markdown, a picture, or text
// (session-resources spec §6.2, §16), with its card and outline (§17). Of the session it knows only [Beside]. Tokens only.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show ViewFocusEvent, ViewFocusState;
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../files/came.dart';
import '../l10n/phone/phone_now.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../platform_caps.dart';
import '../phone/widgets.dart' show phoneTap;
import '../ui/controls.dart';
import '../ui/load_row.dart' show memBytes;
import '../ui/tokens.dart';
import 'beside.dart' show isCard;
import 'browser.dart';
import 'doc_actions.dart';
import 'doc_companions.dart';
import 'md_blocks.dart';
import 'md_view.dart';
import '../canvas/canvas_runtime.dart' show webView2Url;
import 'reader.dart' show openView, readerNoWebView2;
import 'share_link.dart' show shareAsLink, shareMenu;
import 'show_copy.dart';
import 'video_page.dart';
import 'web_page.dart' show openLink;
import '../ui/alert_marks.dart';
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

/// Shows [f], which is Markdown, a picture or text ([viewKindOf]), or the preview of a video, over everything; done when
/// its page, one of the browser's, leaves.
Future<void> openViewer(BuildContext context, ViewFile f) =>
    openInBrowser(context, (_) => f.preview?.kind == PreviewKind.video ? VideoPreviewPage(f) : ViewerPage(f));

/// Whether the person wants all [size] bytes of the file [name] of a preview; [key] begins the keys of the buttons.
/// 「在远端打开」 is on the page.
Future<bool> askForOriginal(BuildContext context, String name, int size, {required String key}) async =>
    await showDialog<bool>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (c) => ControlMetrics(
        minHeight: phoneTap,
        child: AlertDialog(
          title: Text(context.phoneWords.viewOriginalSize(name, memBytes(size))),
          actionsOverflowDirection: VerticalDirection.up,
          actions: [
            RappButton.quiet(key: Key('$key-cancel'), label: context.commonWords.cancel, onPressed: () => Navigator.pop(c, false)),
            RappButton.primary(key: Key('$key-ok'), label: context.phoneWords.viewDownloadAnyway, onPressed: () => Navigator.pop(c, true)),
          ],
        ),
      ),
    ) ??
    false;

/// The widest a column of Markdown is on a computer; the window around it is margin (desk-reader).
const deskMeasure = 760.0;

/// Why a viewer has nothing to see.
enum _Failure { gone, notOpened }

/// The copy [path]. [card]: it is one, and keeps its lines.
Future<List<MdBlock>> _read(String path, ViewKind kind, {required bool card}) async {
  // A byte order mark is dropped.
  final text = const Utf8Decoder(allowMalformed: true).convert(await File(path).readAsBytes()).replaceAll(RegExp(r'\r\n?'), '\n');
  if (kind != ViewKind.markdown) return parsePlain(text);
  return parseApart(text, parse: card ? parseCard : parseMarkdown);
}


class ViewerPage extends StatefulWidget {
  const ViewerPage(this.file, {super.key});
  final ViewFile file;

  @override
  State<ViewerPage> createState() => _ViewerPageState();
}

class _ViewerPageState extends State<ViewerPage> {
  final _at = MdController();
  late final ViewKind _kind;

  /// Null: not read yet, or a picture.
  List<MdBlock>? _blocks;

  /// The headings, by the number of their block.
  var _outline = const <(int, MdHeading)>[];

  /// Why there is nothing to see.
  _Failure? _failure;

  /// Its card and outline, as on the reader.
  late final _companions = DocCompanions(() => _file,
      markdown: _kind == ViewKind.markdown, tell: _tell, words: () => mounted ? context.phoneWords : phoneWordsNow)
    ..addListener(() => setState(() {}));

  /// What is shown: the preview, until the file itself is here.
  late ViewFile _file = widget.file;

  /// The original of the preview is being got, or opened on its device.
  var _waiting = false;
  String get _dir => File(_file.path).parent.path;

  @override
  void initState() {
    super.initState();
    _kind = shownKindOf(_file.path);
    if (!FileSystemEntity.isFileSync(_file.path)) {
      _failure = _Failure.gone;
    } else if (_kind != ViewKind.save) {
      unawaited(_open());
    }
  }

  Future<void> _open() async {
    if (_kind != ViewKind.image) await _load();
    if (_failure == null) await _companions.look();
  }

  @override
  void dispose() {
    if (_waiting) widget.file.preview?.original.stop();
    _companions.dispose();
    _at.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    List<MdBlock>? blocks;
    try {
      blocks = await _read(_file.path, _kind, card: isCard(_file.source));
    } catch (_) {}
    if (!mounted) return;
    setState(() {
      _blocks = blocks;
      if (blocks == null) _failure = FileSystemEntity.isFileSync(_file.path) ? _Failure.notOpened : _Failure.gone;
      _outline = [
        for (final (i, b) in (blocks ?? const <MdBlock>[]).indexed)
          if (b is MdHeading && b.title.isNotEmpty) (i, b),
      ];
    });
  }

  /// Gets the file itself and shows it in the preview's place; by the system when this page cannot show it.
  Future<void> _getOriginal(PreviewOf p) async {
    setState(() => _waiting = true);
    final path = await p.original.fetch(confirm: _confirm);
    if (!mounted) return;
    setState(() => _waiting = false);
    final note = p.original.note.value;
    if (path == null) return note == null ? null : _tell(note);
    final f = ViewFile(
        path: path,
        source: _file.source,
        device: _file.device,
        deviceName: _file.deviceName,
        staleLine: note,
        beside: _file.beside,
        link: _file.link);
    try {
      await showCopy(f, view: (f) async {
        if (mounted) setState(() => _file = f);
      });
    } catch (_) {
      if (mounted) _tell(context.phoneWords.viewNotOpened);
    }
  }

  /// Whether the person wants all [size] bytes.
  Future<bool> _confirm(int size) async => mounted && await askForOriginal(context, nameOf(_file.source), size, key: 'viewer-original');

  /// Has the device of the original open it; this page goes when the app went to the session that did.
  Future<void> _openThere(PreviewOf p) async {
    setState(() => _waiting = true);
    final told = await p.original.openThere();
    if (!mounted) return;
    setState(() => _waiting = false);
    if (told == null) {
      unawaited(Navigator.of(context).maybePop());
    } else if (told.isNotEmpty) {
      _tell(told);
    }
  }

  /// What the preview is, or how far its original is.
  Widget _previewLine(PreviewOf p, TextStyle? style) {
    Widget button(String name, String label, VoidCallback onPressed) => ControlMetrics(
        minHeight: phoneTap, child: RappButton.secondary(key: Key('viewer-$name'), label: label, onPressed: onPressed));
    Widget line(String words, Widget? action) => Wrap(
          spacing: 8,
          crossAxisAlignment: WrapCrossAlignment.center,
          children: [Text(words, style: style), ?action],
        );
    final w = context.phoneWords;
    final orig = p.orig, what = orig == null ? w.viewPreviewPicture : w.viewPreviewPictureOrig(memBytes(orig));
    if (_waiting) {
      // Nothing is said while the person is asked about its size.
      return ValueListenableBuilder(
        valueListenable: p.original.note,
        builder: (_, note, _) => note == null ? line(what, null) : line(note, button('original-stop', context.commonWords.cancel, p.original.stop)),
      );
    }
    return line(what, p.opens ? button('there', w.viewOpenThere, () => _openThere(p)) : null);
  }

  void _tell(String text) {
    if (mounted) sayBar(ScaffoldMessenger.of(context), text);
  }

  Future<void> _share() => shareMenu(context, file: _shareFile, link: _file.link);

  /// Has this computer's app for it open the file (desk-reader).
  Future<void> _openOutside() async {
    final told = await openOutside(_file.path, words: context.phoneWords);
    if (told != null) _tell(told);
  }

  Future<void> _shareFile() async {
    try {
      await mobileChannel.share(_file.path);
    } catch (_) {
      if (mounted) _tell(context.phoneWords.viewNotShared);
    }
  }

  /// The block of the heading that `#name` means; null: there is none.
  int? _headingAt(String ref) {
    var name = ref.substring(1);
    try {
      name = Uri.decodeComponent(name);
    } catch (_) {
      // A stray % is part of the name.
    }
    return headingNames(_blocks ?? const [])[name.toLowerCase()];
  }

  /// To the web, to a heading, or to a copy beside this one.
  Future<void> _follow(String ref) async {
    if (RegExp('^https?:', caseSensitive: false).hasMatch(ref)) {
      return openLink(context, ref, device: _file.deviceName, deviceId: _file.device);
    }
    final heading = ref.startsWith('#') ? _headingAt(ref) : null;
    if (heading != null) return _at.jumpTo(heading);
    final w = mounted ? context.phoneWords : phoneWordsNow;
    final to = copyAt(_dir, ref);
    if (to == null) return _tell(leadsOut(_dir, ref) ? w.viewLinkLeadsOut : w.viewLinkNotFetched);
    final sep = _file.source.contains('/') ? '/' : r'\';
    final source = _file.source.substring(0, _file.source.length - nameOf(_file.source).length) + to.below.join(sep);
    // It need not be from the same time as this one.
    final stale = _file.staleLine == null ? null : gotWords(cameAt(to.path), words: w);
    try {
      final next = ViewFile(
          path: to.path,
          source: source,
          device: _file.device,
          deviceName: _file.deviceName,
          staleLine: stale,
          link: _file.link?.withPath(source));
      final told = await openCopy(next, words: w, view: (f) async {
        if (mounted) await openView(context, f);
      });
      if (told != null) _tell(told);
    } catch (_) {
      _tell(w.viewNotOpened);
    }
  }

  Future<T?> _sheet<T>(Widget child) => showModalBottomSheet<T>(
        context: context,
        sheetAnimationStyle: popupMotion(context),
        isScrollControlled: true,
        backgroundColor: RappTokens.of(context).float.first,
        elevation: 0,
        builder: (_) => KeepKeys(child: child),
      );

  Future<void> _showOutline() async {
    final block = await _sheet<int>(_Outline(_outline));
    if (block != null && mounted) _at.jumpTo(block);
  }

  Future<void> _showCompanion(Companion c) async {
    // A card or an outline is short: parsed here and now.
    final blocks = (c.lines ? parseCard : parseMarkdown)(c.text);
    final ref = await _sheet<String>(_CompanionSheet(blocks, old: c.old, dir: _dir));
    if (ref != null && mounted) await _follow(ref);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text);
    final blocks = _blocks, stale = _file.staleLine, failure = _failure, preview = _file.preview;
    final c = _companions, toc = c.toc, card = c.card, said = c.said;
    final w = context.phoneWords;
    return Scaffold(
      backgroundColor: t.bg,
      body: KeepKeys(
        child: SafeArea(
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            DocBar(title: nameOf(_file.source), onBack: () => Navigator.of(context).maybePop(), items: [
              if (toc != null || _outline.length > 1)
                DocBarItem(DocAction.outline, toc == null ? _showOutline : () => _showCompanion(toc)),
              if (card != null) DocBarItem(DocAction.card, () => _showCompanion(card)),
              if (c.canAsk) DocBarItem(DocAction.askCard, c.asking ? null : c.ask),
              if (preview != null) DocBarItem(DocAction.original, _waiting ? null : () => _getOriginal(preview)),
              // A computer has no share sheet: 分享 is 分享外链's alone there.
              if (caps.systemOpen)
                DocBarItem(DocAction.share, _share)
              else ...[
                if (_file.link case final link?) DocBarItem(DocAction.share, () => shareAsLink(context, link)),
                DocBarItem(DocAction.outside, _openOutside),
              ],
            ], onDone: () => closeBrowser(context)),
            if (preview != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: _previewLine(preview, style?.copyWith(color: t.muted)),
              ),
            if (stale != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: alertText(context, stale, style: style),
              ),
            if (said != null && card == null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
                child: Text(said, key: const Key('doc-said'), style: style?.copyWith(color: t.muted)),
              ),
            // Windows without WebView2: this is the plain way, and the reader is a download away (SF-261228-01).
            if (readerNoWebView2 && _kind == ViewKind.markdown)
              Padding(
                key: const Key('viewer-webview2'),
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: Wrap(spacing: 8, crossAxisAlignment: WrapCrossAlignment.center, children: [
                  Text(w.viewNeedsWebView2, style: style?.copyWith(color: t.muted)),
                  TextButton(
                    key: const Key('viewer-get-webview2'),
                    style: TextButton.styleFrom(padding: EdgeInsets.zero),
                    onPressed: () => unawaited(openLink(context, webView2Url)),
                    child: Text(w.canvasWebView2Get, style: TextStyle(color: t.accent)),
                  ),
                ]),
              ),
            Expanded(
              child: failure != null
                  ? Center(
                      child: Text(switch (failure) {
                      _Failure.gone => w.viewGone,
                      _Failure.notOpened => w.viewNotOpened,
                    }, style: style))
                  : _kind == ViewKind.save
                      ? _SavePage(_shareFile)
                      : _kind == ViewKind.image
                          ? _PicturePage(_file.path)
                          : blocks == null
                              ? Center(child: Text(w.viewOpening, style: style?.copyWith(color: t.muted)))
                              : MdView(
                                  blocks: blocks,
                                  dir: _dir,
                                  controller: _at,
                                  onLink: _follow,
                                  // A long line is hard to read on a computer's wide window; code and logs keep it.
                                  measure: !caps.systemOpen && _kind == ViewKind.markdown ? deskMeasure : null),
            ),
          ]),
        ),
      ),
    );
  }
}

/// A file nothing here shows: it can be saved elsewhere, by way of the share sheet. Straight to the file's: the menu
/// with 分享外链 is the DocBar 分享's.
class _SavePage extends StatelessWidget {
  const _SavePage(this.save);
  final VoidCallback save;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text);
    final w = context.phoneWords;
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          Text(w.viewCantOpenFormat, style: style),
          const SizedBox(height: 4),
          Text(w.viewSaveHint, textAlign: TextAlign.center, style: style?.copyWith(color: t.muted)),
          const SizedBox(height: 16),
          ControlMetrics(
              minHeight: phoneTap,
              child: RappButton.primary(key: const Key('viewer-save'), label: w.viewSaveAs, onPressed: save)),
        ]),
      ),
    );
  }
}

/// A picture as big as the page, to be zoomed.
class _PicturePage extends StatelessWidget {
  const _PicturePage(this.path);
  final String path;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text);
    // Finer than it is shown at first: the person looks closer.
    final width = math.min(4096.0, 3 * MediaQuery.sizeOf(context).width * MediaQuery.devicePixelRatioOf(context));
    return InteractiveViewer(
      maxScale: 10,
      child: SizedBox.expand(
        child: Image(
          image: copyPicture(path, width),
          fit: BoxFit.scaleDown,
          errorBuilder: (_, _, _) => Center(child: Text(context.phoneWords.viewBadPicture, style: style)),
        ),
      ),
    );
  }
}

/// The headings of a document; gives the number of the block that is tapped.
class _Outline extends StatelessWidget {
  const _Outline(this.headings);
  final List<(int, MdHeading)> headings;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text);
    final top = headings.fold(6, (least, h) => math.min(least, h.$2.level));
    return SafeArea(
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.7),
        child: ListView.builder(
          key: const Key('viewer-outline-list'),
          shrinkWrap: headings.length < 50,
          itemCount: headings.length,
          itemBuilder: (context, i) {
            final (block, h) = headings[i];
            return InkWell(
              key: Key('outline-$block'),
              onTap: () => Navigator.pop(context, block),
              child: Container(
                constraints: const BoxConstraints(minHeight: phoneTap),
                padding: EdgeInsets.fromLTRB(16 + 16.0 * (h.level - top), 8, 16, 8),
                alignment: Alignment.centerLeft,
                child: Text(h.title, maxLines: 2, overflow: TextOverflow.ellipsis, style: style),
              ),
            );
          },
        ),
      ),
    );
  }
}

/// A card or an outline; gives the link that is tapped in it, which means what it would in the document, in [dir].
class _CompanionSheet extends StatelessWidget {
  const _CompanionSheet(this.blocks, {required this.old, required this.dir});
  final List<MdBlock> blocks;
  final bool old;
  final String dir;

  @override
  Widget build(BuildContext context) {
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: RappTokens.of(context).warn);
    return SafeArea(
      child: ConstrainedBox(
        key: const Key('viewer-companion'),
        constraints: BoxConstraints(maxHeight: MediaQuery.sizeOf(context).height * 0.7),
        child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          const SizedBox(height: 16),
          if (old) Padding(padding: const EdgeInsets.fromLTRB(16, 0, 16, 8), child: Text(context.phoneWords.viewDocChanged, style: style)),
          Flexible(child: MdView(blocks: blocks, dir: dir, onLink: (ref) => Navigator.pop(context, ref))),
        ]),
      ),
    );
  }
}

/// Keeps the keys of a hardware keyboard on the route it is in while that is the top one. A terminal below asks for them
/// whenever it connects again, and would get them.
class KeepKeys extends StatefulWidget {
  const KeepKeys({super.key, required this.child});
  final Widget child;

  @override
  State<KeepKeys> createState() => _KeepKeysState();
}

class _KeepKeysState extends State<KeepKeys> with WidgetsBindingObserver {
  final _focus = FocusNode(debugLabel: 'viewer');
  ModalRoute<Object?>? _route;

  /// Flutter's view has the keyboard. Not when a native view over it has taken it (the reader's WebView2 on Windows,
  /// SF-261228-01): Flutter parks its focus then, and to take it back would take the keyboard from that view.
  bool _viewHasFocus = true;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    FocusManager.instance.addListener(_take);
  }

  @override
  void didChangeViewFocus(ViewFocusEvent event) {
    // Before the focus is parked: that is told to listeners in a microtask, after every observer.
    _viewHasFocus = event.state == ViewFocusState.focused;
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _route = ModalRoute.of(context);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    FocusManager.instance.removeListener(_take);
    _focus.dispose();
    super.dispose();
  }

  void _take() {
    if (_viewHasFocus && !_focus.hasFocus && (_route?.isCurrent ?? false)) _focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) => Focus(focusNode: _focus, autofocus: true, child: widget.child);
}
