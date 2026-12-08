// The app's own page for a file that came from another device, on a phone or tablet: Markdown, a picture, or text
// (session-resources spec §6.2, §16). It knows the copy only, no session. Tokens only.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:isolate';
import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../mobile_channel.dart';
import '../phone/widgets.dart' show phoneTap;
import '../system_open.dart' show openUrl;
import '../term/open_file.dart' show gotWords, showCopy;
import '../ui/tokens.dart';
import 'md_blocks.dart';
import 'md_view.dart';

/// Where a file is shown: on this page in one of three ways, as a web page, or by the system.
enum ViewKind { markdown, image, text, html, system }

/// Markdown or text of more bytes than this is the system's.
const _maxText = 2 * 1024 * 1024;

const _images = {'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp'};
const _texts = {
  'txt', 'log', 'json', 'yaml', 'yml', 'toml', 'csv', 'rs', 'dart', 'swift', 'kt', 'py', 'js', 'ts', 'go', 'c', 'h', 'cpp',
  'java', 'sh', 'css', 'xml', 'ini', 'conf', 'diff', 'patch', //
};

String _nameOf(String path) => path.split(RegExp(r'[/\\]')).last;

/// By the name of [path] and its [size] in bytes. What could run (`runnable`) is nobody's to show: ask that first.
ViewKind viewKindOf(String path, int size) {
  final name = _nameOf(path).toLowerCase(), dot = name.lastIndexOf('.');
  final ext = dot <= 0 ? null : name.substring(dot + 1);
  if (_images.contains(ext)) return ViewKind.image;
  if (ext == 'html' || ext == 'htm') return ViewKind.html;
  if (size > _maxText) return ViewKind.system;
  if (ext == 'md' || ext == 'markdown') return ViewKind.markdown;
  return ext == null || _texts.contains(ext) ? ViewKind.text : ViewKind.system;
}

/// A copy here of a file of another device.
class ViewFile {
  const ViewFile({required this.path, required this.source, required this.device, this.staleLine});
  final String path;

  /// Its path on [device] (an id).
  final String source, device;

  /// Says that it is a copy from before; null: it is as new as can be.
  final String? staleLine;
}

/// Shows [f], which is Markdown, a picture or text ([viewKindOf]), over everything; done when the person leaves it.
Future<void> openViewer(BuildContext context, ViewFile f) =>
    Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => ViewerPage(f)));

/// Longer Markdown is parsed beside the app, for at most [_parseFor].
const _parseHere = 200 * 1024;
const _parseFor = Duration(seconds: 10);

Future<List<MdBlock>> _read(ViewFile f, ViewKind kind) async {
  // A byte order mark is dropped.
  final text = const Utf8Decoder(allowMalformed: true).convert(await File(f.path).readAsBytes()).replaceAll(RegExp(r'\r\n?'), '\n');
  if (kind == ViewKind.markdown) {
    try {
      if (text.length <= _parseHere) return parseMarkdown(text);
      return await Isolate.run(() => parseMarkdown(text)).timeout(_parseFor);
    } catch (_) {
      // Too much for the parser: as it is written, then.
    }
  }
  return parsePlain(text);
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
  var _failed = false;

  ViewFile get _file => widget.file;
  String get _dir => File(_file.path).parent.path;

  @override
  void initState() {
    super.initState();
    // Who opened it has looked at its size.
    _kind = viewKindOf(_file.path, 0);
    _failed = !FileSystemEntity.isFileSync(_file.path);
    if (!_failed && _kind != ViewKind.image) unawaited(_load());
  }

  @override
  void dispose() {
    _at.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    List<MdBlock>? blocks;
    try {
      blocks = await _read(_file, _kind);
    } catch (_) {}
    if (!mounted) return;
    setState(() {
      _blocks = blocks;
      _failed = blocks == null;
      _outline = [
        for (final (i, b) in (blocks ?? const <MdBlock>[]).indexed)
          if (b is MdHeading && b.title.isNotEmpty) (i, b),
      ];
    });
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

  /// To the web, or to a copy beside this one.
  Future<void> _follow(String ref) async {
    if (RegExp('^https?:', caseSensitive: false).hasMatch(ref)) return openUrl(ref);
    final to = copyAt(_dir, ref);
    if (to == null) return _tell('这个文件没有取来');
    final sep = _file.source.contains('/') ? '/' : r'\';
    final source = _file.source.substring(0, _file.source.length - _nameOf(_file.source).length) + to.below.join(sep);
    // It need not be from the same time as this one.
    final stale = _file.staleLine == null ? null : gotWords(FileStat.statSync(to.path).changed);
    try {
      await showCopy(ViewFile(path: to.path, source: source, device: _file.device, staleLine: stale), view: (f) async {
        if (mounted) await openViewer(context, f);
      });
    } catch (_) {
      _tell('没有打开');
    }
  }

  Future<void> _showOutline() async {
    final block = await showModalBottomSheet<int>(
      context: context,
      isScrollControlled: true,
      backgroundColor: RappTokens.of(context).float.first,
      elevation: 0,
      builder: (_) => KeepKeys(child: _Outline(_outline)),
    );
    if (block != null && mounted) _at.jumpTo(block);
  }

  Widget _button(String name, String label, VoidCallback onTap, TextStyle? style) => InkWell(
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
    final blocks = _blocks, stale = _file.staleLine;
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
                  child: Text(_nameOf(_file.source),
                      maxLines: 1, overflow: TextOverflow.ellipsis, style: style?.copyWith(fontWeight: FontWeight.w600)),
                ),
                if (_outline.length > 1) _button('outline', '大纲', _showOutline, style),
                _button('share', '分享', _share, style),
              ]),
            ),
            if (stale != null)
              Padding(
                padding: const EdgeInsets.fromLTRB(16, 0, 16, 8),
                child: Text(stale, style: style?.copyWith(color: t.warn)),
              ),
            Divider(height: 1, color: t.line),
            Expanded(
              child: _failed
                  ? Center(child: Text('文件已经不在了', style: style))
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
