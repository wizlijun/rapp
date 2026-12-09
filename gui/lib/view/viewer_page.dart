// The app's own page for a file that came from another device, on a phone or tablet: Markdown, a picture, or text
// (session-resources spec §6.2, §16), with its card and outline (§17). Of the session it knows only [Beside]. Tokens only.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../files/came.dart';
import '../mobile_channel.dart';
import '../phone/widgets.dart' show phoneTap;
import '../system_open.dart' show openUrl;
import '../term/files_api.dart';
import '../ui/controls.dart';
import '../ui/load_row.dart' show memBytes;
import '../ui/tokens.dart';
import 'beside.dart';
import 'md_blocks.dart';
import 'md_view.dart';
import 'show_copy.dart';
import 'video_page.dart';

/// Shows [f], which is Markdown, a picture or text ([viewKindOf]), or the preview of a video, over everything; done when
/// the person leaves it.
Future<void> openViewer(BuildContext context, ViewFile f) => Navigator.of(context).push(MaterialPageRoute<void>(
    builder: (_) => f.preview?.kind == PreviewKind.video ? VideoPreviewPage(f) : ViewerPage(f)));

/// Whether the person wants all [size] bytes of the file [name] of a preview; [key] begins the keys of the buttons.
/// 「在远端打开」 is on the page.
Future<bool> askForOriginal(BuildContext context, String name, int size, {required String key}) async =>
    await showDialog<bool>(
      context: context,
      builder: (c) => ControlMetrics(
        minHeight: phoneTap,
        child: AlertDialog(
          title: Text('$name 有 ${memBytes(size)}'),
          actionsOverflowDirection: VerticalDirection.up,
          actions: [
            RappButton.quiet(key: Key('$key-cancel'), label: '取消', onPressed: () => Navigator.pop(c, false)),
            RappButton.primary(key: Key('$key-ok'), label: '仍然下载', onPressed: () => Navigator.pop(c, true)),
          ],
        ),
      ),
    ) ??
    false;

/// How often a card that was asked for is looked for, and how long.
const _lookEvery = Duration(seconds: 5), _lookFor = Duration(minutes: 3);

/// The copy [path]. [card]: it is one, and keeps its lines.
Future<List<MdBlock>> _read(String path, ViewKind kind, {required bool card}) async {
  // A byte order mark is dropped.
  final text = const Utf8Decoder(allowMalformed: true).convert(await File(path).readAsBytes()).replaceAll(RegExp(r'\r\n?'), '\n');
  if (kind != ViewKind.markdown) return parsePlain(text);
  return parseApart(text, parse: card ? parseCard : parseMarkdown);
}

/// A card or an outline that is here. [old]: the document was changed after it was written.
typedef _Companion = ({List<MdBlock> blocks, bool old});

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
  String? _failure;

  static const _gone = '文件已经不在了';

  _Companion? _card, _toc;

  /// The outline that did not come, as it was listed: too big, or gone.
  TermFile? _noToc;

  /// The session has said that there is no card.
  var _noCard = false;

  /// The session is being asked for one.
  var _asking = false;

  /// What came of asking it; null: it was not asked.
  String? _asked;

  /// Run while a card that was asked for is looked for.
  Timer? _again, _end;
  var _looking = false;

  /// What is shown: the preview, until the file itself is here.
  late ViewFile _file = widget.file;

  /// The original of the preview is being got, or opened on its device.
  var _waiting = false;
  String get _dir => File(_file.path).parent.path;

  @override
  void initState() {
    super.initState();
    // Who opened it has looked at its size.
    _kind = viewKindOf(_file.path, 0);
    if (!FileSystemEntity.isFileSync(_file.path)) {
      _failure = _gone;
    } else {
      unawaited(_open());
    }
  }

  Future<void> _open() async {
    if (_kind != ViewKind.image) await _load();
    if (_failure == null) await _look();
  }

  @override
  void dispose() {
    if (_waiting) widget.file.preview?.original.stop();
    _stopLooking();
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
      if (blocks == null) _failure = FileSystemEntity.isFileSync(_file.path) ? '没有打开' : _gone;
      _outline = [
        for (final (i, b) in (blocks ?? const <MdBlock>[]).indexed)
          if (b is MdHeading && b.title.isNotEmpty) (i, b),
      ];
    });
  }

  /// Asks what there is beside the document, and gets what is not here yet. When that fails nothing is said, and all stays as
  /// it is; but when the session has ended, no card is waited for any more.
  Future<void> _look() async {
    final beside = _file.beside;
    if (beside == null || _looking || !mounted) return;
    _looking = true;
    try {
      final (:card, :toc) = await beside.look();
      if (!mounted) return;
      await Future.wait([
        if (_card == null)
          _bring(beside, card, (c) {
            _card = c;
            _noCard = c == null;
            if (c != null) _stopLooking();
          }),
        if (_toc == null && toc != _noToc)
          _bring(beside, toc, (c) {
            _toc = c;
            _noToc = c == null ? toc : null;
          }),
      ]);
    } on FileError catch (e) {
      if (e.why != 'no session' || !mounted || !(_again?.isActive ?? false)) return;
      _stopLooking();
      setState(() => _asked = '那个会话已经结束');
    } catch (_) {
      // The document is here: that is what was asked for.
    } finally {
      _looking = false;
    }
  }

  /// Gives [keep] what [f] is, or null when there is none: one that is too big, or has gone since, counts as none.
  Future<void> _bring(Beside beside, TermFile? f, void Function(_Companion? c) keep) async {
    _Companion? c;
    try {
      if (f != null) {
        final path = await beside.fetch(f);
        // A copy has the time of its source.
        DateTime changed(String path) => FileStat.statSync(path).modified;
        c = (blocks: await _read(path, ViewKind.markdown, card: isCard(f.path)), old: changed(path).isBefore(changed(_file.path)));
      }
    } on FileError catch (e) {
      if (e is! FileTooBig && e.why != 'gone') rethrow;
    }
    if (mounted) setState(() => keep(c));
  }

  void _stopLooking() {
    _again?.cancel();
    _end?.cancel();
  }

  Future<void> _askForCard(Beside beside) async {
    final why = beside.whyNotAsk();
    if (why != null) return _tell(why);
    setState(() => _asking = true);
    String? refused;
    try {
      await beside.askForCard();
    } on NotAsked catch (e) {
      refused = e.words;
    }
    if (!mounted) return;
    setState(() {
      _asking = false;
      if (refused == null) _asked = '已经请它写了，写好会出现在这里';
    });
    if (refused != null) return _tell(refused);
    _again = Timer.periodic(_lookEvery, (_) => _look());
    _end = Timer(_lookFor, () {
      _stopLooking();
      setState(() => _asked = '还没有写好，可以去那个会话看看');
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
    final f = ViewFile(path: path, source: _file.source, device: _file.device, staleLine: note, beside: _file.beside);
    try {
      await showCopy(f, view: (f) async {
        if (mounted) setState(() => _file = f);
      });
    } catch (_) {
      _tell('没有打开');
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
    final orig = p.orig, what = orig == null ? '预览图' : '预览图 · 原图 ${memBytes(orig)}';
    if (_waiting) {
      // Nothing is said while the person is asked about its size.
      return ValueListenableBuilder(
        valueListenable: p.original.note,
        builder: (_, note, _) => note == null ? line(what, null) : line(note, button('original-stop', '取消', p.original.stop)),
      );
    }
    return line(what, p.opens ? button('there', '在远端打开', () => _openThere(p)) : null);
  }

  void _tell(String text) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
  }

  Future<void> _share() async {
    try {
      await mobileChannel.share(_file.path);
    } catch (_) {
      _tell('没有分享出去');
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
    if (RegExp('^https?:', caseSensitive: false).hasMatch(ref)) return openUrl(ref);
    final heading = ref.startsWith('#') ? _headingAt(ref) : null;
    if (heading != null) return _at.jumpTo(heading);
    final to = copyAt(_dir, ref);
    if (to == null) return _tell(leadsOut(_dir, ref) ? '这里打不开这个链接' : '这个文件没有取来');
    final sep = _file.source.contains('/') ? '/' : r'\';
    final source = _file.source.substring(0, _file.source.length - nameOf(_file.source).length) + to.below.join(sep);
    // It need not be from the same time as this one.
    final stale = _file.staleLine == null ? null : gotWords(cameAt(to.path));
    try {
      await showCopy(ViewFile(path: to.path, source: source, device: _file.device, staleLine: stale), view: (f) async {
        if (mounted) await openViewer(context, f);
      });
    } catch (_) {
      _tell('没有打开');
    }
  }

  Future<T?> _sheet<T>(Widget child) => showModalBottomSheet<T>(
        context: context,
        isScrollControlled: true,
        backgroundColor: RappTokens.of(context).float.first,
        elevation: 0,
        builder: (_) => KeepKeys(child: child),
      );

  Future<void> _showOutline() async {
    final block = await _sheet<int>(_Outline(_outline));
    if (block != null && mounted) _at.jumpTo(block);
  }

  Future<void> _showCompanion(_Companion c) async {
    final ref = await _sheet<String>(_CompanionSheet(c, dir: _dir));
    if (ref != null && mounted) await _follow(ref);
  }

  /// 「卡片」, or how to get one; null: nothing is known of any.
  Widget? _cardRow(TextStyle? style) {
    final card = _card, beside = _file.beside, asked = _asked;
    final Widget button;
    if (card != null) {
      button = RappButton.secondary(key: const Key('viewer-card'), label: '卡片', onPressed: () => _showCompanion(card));
    } else if (asked != null) {
      return Text(asked, style: style);
    } else if (beside != null && _noCard && _kind == ViewKind.markdown) {
      button = RappButton.secondary(
          key: const Key('viewer-ask-card'), label: '生成卡片', onPressed: _asking ? null : () => _askForCard(beside));
    } else {
      return null;
    }
    return ControlMetrics(minHeight: phoneTap, child: Align(alignment: Alignment.centerLeft, child: button));
  }

  Widget _button(String name, String label, VoidCallback? onTap, TextStyle? style) => InkWell(
        key: Key('viewer-$name'),
        onTap: onTap,
        child: Container(
          constraints: const BoxConstraints(minWidth: phoneTap, minHeight: phoneTap),
          alignment: Alignment.center,
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Text(label, style: style),
        ),
      );

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text);
    final blocks = _blocks, stale = _file.staleLine, failure = _failure, toc = _toc, preview = _file.preview;
    final cardRow = _cardRow(style?.copyWith(color: t.muted));
    return Scaffold(
      backgroundColor: t.bg,
      body: KeepKeys(
        child: SafeArea(
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            // As much as an app bar lets its letters grow: the buttons must all fit.
            MediaQuery.withClampedTextScaling(
              maxScaleFactor: 1.3,
              child: Row(children: [
                _button('back', '返回', () => Navigator.of(context).maybePop(), style),
                Expanded(
                  child: Text(nameOf(_file.source),
                      maxLines: 1, overflow: TextOverflow.ellipsis, style: style?.copyWith(fontWeight: FontWeight.w600)),
                ),
                if (toc != null || _outline.length > 1)
                  _button('outline', '大纲', toc == null ? _showOutline : () => _showCompanion(toc), style),
                if (preview != null)
                  _button('original', '原图', _waiting ? null : () => _getOriginal(preview),
                      _waiting ? style?.copyWith(color: t.muted) : style),
                _button('share', '分享', _share, style),
              ]),
            ),
            if (preview != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: _previewLine(preview, style?.copyWith(color: t.muted)),
              ),
            if (stale != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: Text(stale, style: style?.copyWith(color: t.warn)),
              ),
            if (cardRow != null) Padding(padding: const EdgeInsets.fromLTRB(16, 0, 16, 8), child: cardRow),
            Divider(height: 1, color: t.line),
            Expanded(
              child: failure != null
                  ? Center(child: Text(failure, style: style))
                  : _kind == ViewKind.image
                      ? _PicturePage(_file.path)
                      : blocks == null
                          ? Center(child: Text('正在打开…', style: style?.copyWith(color: t.muted)))
                          : MdView(blocks: blocks, dir: _dir, controller: _at, onLink: _follow),
            ),
          ]),
        ),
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
          errorBuilder: (_, _, _) => Center(child: Text('这张图打不开', style: style)),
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
  const _CompanionSheet(this.companion, {required this.dir});
  final _Companion companion;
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
          if (companion.old) Padding(padding: const EdgeInsets.fromLTRB(16, 0, 16, 8), child: Text('文档后来改过', style: style)),
          Flexible(child: MdView(blocks: companion.blocks, dir: dir, onLink: (ref) => Navigator.pop(context, ref))),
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

class _KeepKeysState extends State<KeepKeys> {
  final _focus = FocusNode(debugLabel: 'viewer');
  ModalRoute<Object?>? _route;

  @override
  void initState() {
    super.initState();
    FocusManager.instance.addListener(_take);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    _route = ModalRoute.of(context);
  }

  @override
  void dispose() {
    FocusManager.instance.removeListener(_take);
    _focus.dispose();
    super.dispose();
  }

  void _take() {
    if (!_focus.hasFocus && (_route?.isCurrent ?? false)) _focus.requestFocus();
  }

  @override
  Widget build(BuildContext context) => Focus(focusNode: _focus, autofocus: true, child: widget.child);
}
