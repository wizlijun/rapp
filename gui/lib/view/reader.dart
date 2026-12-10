// The reader on a phone or tablet (built-in browser spec §5.1, §6; reader-toolbar spec §4.3): a Flutter page with the app's
// bar (DocBar) over the app's own web page in a platform view (`rapp/reader`). Dart reads the document, gives it and the
// app's colours to the view when it is made, and opens the page's outline and card panels; the view tells only what the
// person tapped (a file of the directory) or that it cannot be. The card and the outline are DocCompanions', as on the
// Flutter viewer.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../files/came.dart';
import '../mobile_channel.dart';
import '../ui/tokens.dart';
import 'beside.dart' show isCard;
import 'doc_actions.dart';
import 'doc_companions.dart';
import 'md_view.dart' show copyAt, leadsOut;
import 'show_copy.dart';
import 'viewer_page.dart' show KeepKeys, ViewerPage, openViewer;

export 'doc_companions.dart' show readCopy;

/// Whether this platform has the reader view; elsewhere the Flutter viewer shows Markdown and text.
@visibleForTesting
bool readerHere = Platform.isIOS || Platform.isAndroid;

/// Makes the reader's platform view with its creation [params]; [created] once it is there. Tests put their own in.
@visibleForTesting
Widget Function(Map<String, Object?> params, VoidCallback created) readerView = _platformView;

const _viewType = 'rapp/reader';

/// The web view takes every touch on it at once: it scrolls and taps itself, and nothing of Flutter's is under it.
final _gestures = <Factory<OneSequenceGestureRecognizer>>{Factory(EagerGestureRecognizer.new)};

Widget _platformView(Map<String, Object?> params, VoidCallback created) => Platform.isIOS
    ? UiKitView(
        viewType: _viewType,
        creationParams: params,
        creationParamsCodec: const StandardMessageCodec(),
        gestureRecognizers: _gestures,
        onPlatformViewCreated: (_) => created(),
      )
    : AndroidView(
        viewType: _viewType,
        creationParams: params,
        creationParamsCodec: const StandardMessageCodec(),
        gestureRecognizers: _gestures,
        onPlatformViewCreated: (_) => created(),
      );

var _made = 0;

/// The extension of [name], in small letters; '' when it has none.
String _extOf(String name) {
  final dot = name.lastIndexOf('.');
  return dot <= 0 ? '' : name.substring(dot + 1).toLowerCase();
}

/// Shows [f], which is Markdown, a picture or text ([viewKindOf]), over everything; done when the person leaves it.
/// Markdown and text are the reader's where there is one (built-in browser spec §10, segment 1); pictures, and what the reader
/// cannot show, the Flutter viewer's.
Future<void> openView(BuildContext context, ViewFile f, {MobileChannel? channel}) async {
  final kind = viewKindOf(f.path, 0);
  if (readerHere && (kind == ViewKind.markdown || kind == ViewKind.text)) {
    try {
      return await openReader(context, f, kind, channel: channel);
    } on FileSystemException {
      // The viewer says what is wrong with it.
    }
  }
  if (context.mounted) await openViewer(context, f);
}

/// Shows [f], Markdown or text ([kind]), in the reader; done when the person leaves it. Throws FileSystemException when it
/// cannot be read.
Future<void> openReader(BuildContext context, ViewFile f, ViewKind kind, {MobileChannel? channel}) {
  final text = readCopy(f.path);
  return Navigator.of(context).push(MaterialPageRoute<void>(
    builder: (_) => ReaderPage(f, kind: kind, text: text, channel: channel ?? mobileChannel),
  ));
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
  late final _companions = DocCompanions(() => widget.file, markdown: _markdown, tell: _tell)..addListener(_changed);
  late final StreamSubscription<PageEvent> _events;
  late final bool _outline = _markdown && hasOutline(widget.text);

  /// The view is there to be told.
  var _up = false;

  /// Its creation parameters, made once: the view is not made again when the page is built again.
  Map<String, Object?>? _params;

  bool get _markdown => widget.kind == ViewKind.markdown;
  MobileChannel get _ch => widget.channel;
  String get _dir => File(widget.file.path).parent.path;

  @override
  void initState() {
    super.initState();
    _events = _ch.pageEvents.where((e) => e.id == _id).listen(_on);
    unawaited(_companions.look());
  }

  @override
  void dispose() {
    unawaited(_events.cancel());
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
  }

  void _panel(String name) => unawaited(_ch.readerPanel(_id, name).catchError((_) {}));

  void _tell(String text) {
    if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text)));
  }

  void _on(PageEvent e) {
    switch (e) {
      case ReaderOpen(:final rel):
        unawaited(_follow(rel));
      case ReaderFailed():
        // This page gives way where it stands, which need not be on top: a reader opened from it may be.
        final route = mounted ? ModalRoute.of(context) : null;
        if (route != null && route.isActive) {
          Navigator.of(context).replace(oldRoute: route, newRoute: MaterialPageRoute<void>(builder: (_) => ViewerPage(widget.file)));
        }
      case _:
        break;
    }
  }

  Future<void> _share() async {
    try {
      await _ch.share(widget.file.path);
    } catch (_) {
      _tell('没有分享出去');
    }
  }

  /// A copy beside this one: Markdown and text in another reader, what else by [showCopy], a picture by the system's preview
  /// this segment.
  Future<void> _follow(String rel) async {
    final f = widget.file;
    final to = copyAt(_dir, rel);
    if (to == null) return _tell(leadsOut(_dir, rel) ? '这里打不开这个链接' : '这个文件没有取来');
    final source = f.source, sep = source.contains('/') ? '/' : r'\';
    // It need not be from the same time as this one.
    final next = ViewFile(
      path: to.path,
      source: source.substring(0, source.length - nameOf(source).length) + to.below.join(sep),
      device: f.device,
      staleLine: f.staleLine == null ? null : gotWords(cameAt(to.path)),
    );
    try {
      await showCopy(next, view: (n) async {
        final kind = viewKindOf(n.path, 0);
        if (kind == ViewKind.image) return _ch.openFile(n.path);
        if (mounted) await openReader(context, n, kind, channel: _ch);
      });
    } catch (_) {
      _tell('没有打开');
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final c = _companions, card = c.card, said = c.said, stale = widget.file.staleLine;
    final params = _params ??= {
      'id': _id,
      'path': widget.file.path,
      'doc': jsonEncode({
        'kind': _markdown ? 'markdown' : 'text',
        'name': nameOf(widget.file.source),
        'ext': _extOf(nameOf(widget.file.source)),
        'text': widget.text,
        // A card keeps its lines, as on the viewer.
        'lines': isCard(widget.file.source),
      }),
      'theme': jsonEncode(pageTheme(t)),
    };
    return Scaffold(
      backgroundColor: t.bg,
      body: KeepKeys(
        child: SafeArea(
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            DocBar(title: nameOf(widget.file.source), onBack: () => Navigator.of(context).maybePop(), items: [
              if (c.toc != null || _outline) DocBarItem(DocAction.outline, () => _panel('outline')),
              if (card != null) DocBarItem(DocAction.card, () => _panel('card')),
              if (c.canAsk) DocBarItem(DocAction.askCard, c.asking ? null : c.ask),
              DocBarItem(DocAction.share, _share),
            ]),
            if (stale != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
                child: Text(stale, style: style?.copyWith(color: t.warn)),
              ),
            if (said != null && card == null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 8, 16, 8),
                child: Text(said, key: const Key('doc-said'), style: style?.copyWith(color: t.muted)),
              ),
            Expanded(child: readerView(params, _created)),
          ]),
        ),
      ),
    );
  }
}
