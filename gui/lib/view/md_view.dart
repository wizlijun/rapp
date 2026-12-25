// The blocks of a document on the screen (session-resources spec §16). Nothing here goes to the network. Tokens only.
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart' show SelectedContent;

import '../l10n/words.dart';
import '../ui/tokens.dart';
import 'md_blocks.dart';

const _inset = 16.0;

/// The gap after a block, and after one that the next follows closely.
const _gap = 12.0, _joinedGap = 4.0;

/// A table's column is no wider than this.
const _cellWidth = 280.0;

/// Deeper in lists and quotes, a block goes in no further: a narrow screen has no room left for its words.
const _maxLeads = 6;

/// The copy that [ref], written in a document of the directory [dir], means, and the way there from [dir]. Null when there is
/// none: what is outside [dir] counts as none, by its text (then the disk is not asked at all) or by where a link leads.
({String path, List<String> below})? copyAt(String dir, String ref) {
  final sep = Platform.pathSeparator;
  for (final below in _waysBelow(dir, ref)) {
    try {
      final real = File([dir, ...below].join(sep)).resolveSymbolicLinksSync();
      final inside = real.startsWith('${Directory(dir).resolveSymbolicLinksSync()}$sep');
      if (inside && FileSystemEntity.isFileSync(real)) return (path: real, below: below);
    } on FileSystemException {
      // Not there.
    }
  }
  return null;
}

/// Whether [ref] means something outside [dir], by its text: no copy of it can ever be there.
bool leadsOut(String dir, String ref) {
  final path = _pathIn(ref);
  return path == null || _wayBelow(dir, path.replaceAll(r'\', '/')) == null;
}

/// The ways from [dir] down to what [ref] can mean, by its text alone.
List<List<String>> _waysBelow(String dir, String ref) {
  final path = _pathIn(ref);
  if (path == null) return const [];
  // A document from Windows may write `\`, which elsewhere is a letter of a name.
  return [?_wayBelow(dir, path), if (path.contains(r'\')) ?_wayBelow(dir, path.replaceAll(r'\', '/'))];
}

/// The path that [ref] names, without `#…` and `?…`; null for one with a scheme.
String? _pathIn(String ref) {
  final path = ref.split(RegExp('[#?]')).first;
  if (path.contains(RegExp(r'^[A-Za-z0-9+.-]+:'))) return null;
  try {
    return Uri.decodeComponent(path);
  } catch (_) {
    return path; // a stray % is part of the name
  }
}

List<String>? _wayBelow(String dir, String path) {
  if (path.isEmpty || path.startsWith('/') || path.contains('\x00')) return null;
  final top = dir.split(RegExp(Platform.isWindows ? r'[/\\]' : '/')), at = List.of(top);
  for (final p in path.split('/')) {
    if (p == '..') {
      if (at.isNotEmpty) at.removeLast();
    } else if (p.isNotEmpty && p != '.') {
      at.add(p);
    }
  }
  return at.length > top.length && listEquals(at.sublist(0, top.length), top) ? at.sublist(top.length) : null;
}

/// A picture is decoded no higher than this: a long screenshot would take hundreds of MB, and no graphics chip takes it whole.
const _maxHeight = 8192;

/// The picture in the copy [path], decoded at most [width] pixels wide.
ImageProvider copyPicture(String path, double width) => ResizeImage(_CopyImage(File(path)),
    width: math.max(1, width.ceil()), height: _maxHeight, policy: ResizeImagePolicy.fit);

/// Whether the picture in the copy [path] is so high that [copyPicture] has less than half its width, for the height alone.
/// Only its head is decoded. False for what is no picture.
Future<bool> isTooHigh(String path) async {
  try {
    final bytes = await ui.ImmutableBuffer.fromFilePath(path);
    try {
      final head = await ui.ImageDescriptor.encoded(bytes);
      final high = head.height > 2 * _maxHeight;
      head.dispose();
      return high;
    } finally {
      bytes.dispose();
    }
  } catch (_) {
    return false;
  }
}

/// A newer copy has the path of the one before: without its stat, the old picture would still be shown.
/// On Windows `changed` is creation time and does not update on overwrite, so track `modified` and `size` too.
class _CopyImage extends FileImage {
  _CopyImage(super.file) : _stat = file.statSync();
  final FileStat _stat;

  @override
  bool operator ==(Object other) =>
      super == other &&
      other is _CopyImage &&
      other._stat.changed == _stat.changed &&
      other._stat.modified == _stat.modified &&
      other._stat.size == _stat.size;

  @override
  int get hashCode => Object.hash(super.hashCode, _stat.changed, _stat.modified, _stat.size);
}

class MdController extends ChangeNotifier {
  int _block = 0;

  /// Brings block number [block] to the top.
  void jumpTo(int block) {
    _block = block;
    notifyListeners();
  }
}

class MdView extends StatefulWidget {
  const MdView({super.key, required this.blocks, required this.dir, this.controller, required this.onLink, this.measure});
  final List<MdBlock> blocks;

  /// The widest its words are, in the middle; the rest of the width is margin, which scrolls it too. Null: all of it.
  final double? measure;

  /// Where the document is: its pictures are here or below.
  final String dir;

  /// Null: nobody jumps, and it is no higher than its blocks.
  final MdController? controller;

  /// A tap on a link, or on a picture that is none: where it leads, as it is written.
  final void Function(String ref) onLink;

  @override
  State<MdView> createState() => _MdViewState();
}

class _MdViewState extends State<MdView> {
  final _scroll = ScrollController(), _whole = _Whole();

  /// The list begins at this block, and grows from there both ways: a jump lays out nothing that lies between.
  int _from = 0;

  @override
  void initState() {
    super.initState();
    widget.controller?.addListener(_jump);
  }

  @override
  void didUpdateWidget(MdView old) {
    super.didUpdateWidget(old);
    if (old.controller != widget.controller) {
      old.controller?.removeListener(_jump);
      widget.controller?.addListener(_jump);
    }
  }

  @override
  void dispose() {
    widget.controller?.removeListener(_jump);
    _scroll.dispose();
    _whole.dispose();
    super.dispose();
  }

  void _jump() {
    setState(() => _from = widget.controller!._block.clamp(0, math.max(0, widget.blocks.length - 1)));
    if (_scroll.hasClients) _scroll.jumpTo(0);
  }

  @override
  Widget build(BuildContext context) {
    final blocks = widget.blocks, from = math.min(_from, blocks.length);
    final low = widget.controller == null;
    const start = ValueKey('start');
    return LayoutBuilder(builder: (context, c) {
      final side = switch (widget.measure) {
        final m? => math.max(_inset, (c.maxWidth - m) / 2),
        null => _inset,
      };
      final width = c.maxWidth - 2 * side;
      Widget block(int i) => _Block(key: ValueKey(i), block: blocks[i], width: width, dir: widget.dir, onLink: widget.onLink);
      Widget part({Key? key, required int count, required int Function(int) at}) => SliverPadding(
            key: key,
            padding: EdgeInsets.symmetric(horizontal: side),
            sliver: SliverList.builder(itemCount: count, itemBuilder: (_, i) => block(at(i))),
          );
      return SelectionArea(
        child: SelectionContainer(
          delegate: _whole,
          child: CustomScrollView(
            controller: _scroll,
            shrinkWrap: low,
            center: low ? null : start,
            slivers: [
              if (!low) part(count: from, at: (i) => from - 1 - i),
              part(key: start, count: blocks.length - from, at: (i) => from + i),
              const SliverToBoxAdapter(child: SizedBox(height: _inset)),
            ],
          ),
        ),
      );
    });
  }
}

/// All that is selected, without the line's end after the last block ([_Ended]).
class _Whole extends StaticSelectionContainerDelegate {
  @override
  SelectedContent? getSelectedContent() {
    final text = super.getSelectedContent()?.plainText;
    return text == null ? null : SelectedContent(plainText: text.replaceFirst(RegExp(r'[\t\n]+$'), ''));
  }
}

/// What is selected in [child], with [end] after it: else the words of blocks and cells are copied without anything between.
class _Ended extends StatefulWidget {
  const _Ended({required this.end, required this.child});
  final String end;
  final Widget child;

  @override
  State<_Ended> createState() => _EndedState();
}

class _EndedState extends State<_Ended> {
  late final _delegate = _EndedDelegate(() => widget.end);

  @override
  void dispose() {
    _delegate.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => SelectionContainer(delegate: _delegate, child: widget.child);
}

class _EndedDelegate extends StaticSelectionContainerDelegate {
  _EndedDelegate(this.end);
  final String Function() end;

  @override
  SelectedContent? getSelectedContent() {
    final text = super.getSelectedContent()?.plainText;
    return text == null ? null : SelectedContent(plainText: '$text${end()}');
  }
}

class _Block extends StatelessWidget {
  const _Block({super.key, required this.block, required this.width, required this.dir, required this.onLink});
  final MdBlock block;
  final double width;
  final String dir;
  final void Function(String ref) onLink;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final body = Theme.of(context).textTheme.bodyMedium!.copyWith(color: t.text);
    final size = body.fontSize ?? t.textSize;
    final mono = t.monoOf(body);
    final em = MediaQuery.textScalerOf(context).scale(size);
    double wide(MdLead l) => l.quote ? 12 : l.chars * em * 0.65 + 6;
    final leads = block.leads.take(_maxLeads).toList();
    final room = math.max(em, width - leads.fold(0.0, (sum, l) => sum + wide(l)));
    final gap = block.joins ? _joinedGap : _gap;

    Widget words(List<MdRun> runs, TextStyle style, {double? width, TextAlign align = TextAlign.start}) =>
        _Words(runs: runs, style: style, width: width ?? room, align: align, dir: dir, onLink: onLink);
    Widget across(Widget child) => SingleChildScrollView(scrollDirection: Axis.horizontal, child: child);

    Widget child = switch (block) {
      MdHeading(:final level, :final runs) => Padding(
          padding: const EdgeInsets.only(top: 8),
          child: words(runs, body.copyWith(fontWeight: FontWeight.w700, fontSize: size + math.max(0, 8 - 2 * level))),
        ),
      MdPara(:final runs) => words(runs, body),
      MdPlain(:final text) => Text(text, style: mono),
      MdCode(:final text) => Container(
          width: double.infinity,
          padding: const EdgeInsets.all(8),
          // Paper's raise is the white paper itself: a frame tells the block apart.
          decoration: BoxDecoration(color: t.raise.first, border: t.eink ? t.frame() : null),
          child: across(Text(text, style: mono, softWrap: false)),
        ),
      MdRule() => Divider(color: t.line, height: t.stroke),
      MdTable(:final rows, :final aligns) => across(Table(
          defaultColumnWidth: const IntrinsicColumnWidth(),
          border: TableBorder.all(color: t.line, width: t.stroke),
          children: [
            for (final (y, row) in rows.indexed)
              TableRow(children: [
                for (final (x, cell) in row.indexed)
                  Container(
                    constraints: const BoxConstraints(maxWidth: _cellWidth),
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                    child: _Ended(
                      end: x < row.length - 1 ? '\t' : '\n',
                      child: words(
                        cell,
                        y == 0 ? body.copyWith(fontWeight: FontWeight.w700) : body,
                        width: _cellWidth - 16,
                        align: switch (aligns[x]) { 'center' => TextAlign.center, 'right' => TextAlign.right, _ => TextAlign.start },
                      ),
                    ),
                  ),
              ]),
          ],
        )),
    };
    child = Padding(padding: EdgeInsets.only(bottom: block is MdPlain ? 0 : gap), child: child);

    for (final l in leads.reversed) {
      if (l.quote) {
        child = Container(
          decoration: BoxDecoration(border: Border(left: BorderSide(color: t.line, width: 3))),
          padding: const EdgeInsets.only(left: 9),
          child: child,
        );
      } else {
        child = Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
          SizedBox(
            width: wide(l),
            child: switch (l.done) {
              null => l.marker == null ? null : SelectionContainer.disabled(child: Text(l.marker!, style: body, softWrap: false)),
              final done => Align(
                  alignment: Alignment.topLeft,
                  heightFactor: 1,
                  child: Icon(done ? Icons.check_box : Icons.check_box_outline_blank,
                      size: em * 1.2, color: t.text, semanticLabel: done ? context.phoneWords.viewChecked : context.phoneWords.viewUnchecked),
                ),
            },
          ),
          Expanded(child: child),
        ]);
      }
    }
    return _Ended(end: '\n', child: child);
  }
}

/// Words and pictures after one another. A picture does not stand in a line of words.
class _Words extends StatefulWidget {
  const _Words({required this.runs, required this.style, required this.width, required this.align, required this.dir, required this.onLink});
  final List<MdRun> runs;
  final TextStyle style;

  /// The most a picture may take.
  final double width;
  final TextAlign align;
  final String dir;
  final void Function(String ref) onLink;

  @override
  State<_Words> createState() => _WordsState();
}

class _WordsState extends State<_Words> {
  /// By where they lead. They stay over a build: the app builds anew at any change of a session, under a finger too.
  final _taps = <String, TapGestureRecognizer>{};

  @override
  void dispose() {
    for (final r in _taps.values) {
      r.dispose();
    }
    super.dispose();
  }

  TextSpan _span(MdRun r, RappTokens t) {
    final link = r.link;
    final tap = link == null ? null : (_taps[link] ??= TapGestureRecognizer()..onTap = () => widget.onLink(link));
    final style = TextStyle(
      fontWeight: r.bold ? FontWeight.w700 : null,
      fontStyle: r.italic ? FontStyle.italic : null,
      // Paper: links in its blue.
      color: link != null && t.eink ? t.info : null,
      backgroundColor: r.code ? t.raise.first : null,
      decoration: r.strike || link != null
          ? TextDecoration.combine([if (r.strike) TextDecoration.lineThrough, if (link != null) TextDecoration.underline])
          : null,
    );
    return TextSpan(text: r.text, style: r.code ? t.monoOf(style) : style, recognizer: tap);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final parts = <Widget>[];
    for (var i = 0; i < widget.runs.length;) {
      final picture = widget.runs[i].picture != null, from = i;
      while (i < widget.runs.length && (widget.runs[i].picture != null) == picture) {
        i++;
      }
      final runs = widget.runs.sublist(from, i);
      if (picture) {
        parts.add(Wrap(spacing: 8, runSpacing: 4, children: [
          for (final r in runs)
            _Picture(key: ValueKey((widget.dir, r.picture)), run: r, style: widget.style, width: widget.width, dir: widget.dir, onLink: widget.onLink),
        ]));
      } else if (runs.any((r) => r.text.trim().isNotEmpty)) {
        parts.add(Text.rich(TextSpan(children: [for (final r in runs) _span(r, t)]), style: widget.style, textAlign: widget.align));
      }
    }
    return switch (parts) {
      [] => Text('', style: widget.style),
      [final one] => one,
      _ => Column(
          crossAxisAlignment: switch (widget.align) {
            TextAlign.center => CrossAxisAlignment.center,
            TextAlign.right => CrossAxisAlignment.end,
            _ => CrossAxisAlignment.start,
          },
          mainAxisSize: MainAxisSize.min,
          spacing: 4,
          children: parts,
        ),
    };
  }
}

class _Picture extends StatefulWidget {
  const _Picture({super.key, required this.run, required this.style, required this.width, required this.dir, required this.onLink});
  final MdRun run;
  final TextStyle style;
  final double width;
  final String dir;
  final void Function(String ref) onLink;

  @override
  State<_Picture> createState() => _PictureState();
}

class _PictureState extends State<_Picture> {
  late final _path = copyAt(widget.dir, widget.run.picture!)?.path;

  /// The last name in what the document writes, else its description.
  String get _name {
    final ref = widget.run.picture!;
    final name = ref.startsWith('data:') ? '' : ref.split(RegExp('[#?]')).first.split(RegExp(r'[/\\]')).last;
    if (name.isEmpty) return widget.run.text;
    try {
      return Uri.decodeComponent(name);
    } catch (_) {
      return name;
    }
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context), path = _path, r = widget.run;
    final missing = Text(context.phoneWords.viewNoPicture(_name), style: widget.style.copyWith(color: t.muted));
    final child = path == null
        ? missing
        : ConstrainedBox(
            constraints: BoxConstraints(maxWidth: widget.width),
            child: Image(
              image: copyPicture(path, widget.width * MediaQuery.devicePixelRatioOf(context)),
              semanticLabel: r.text.isEmpty ? _name : r.text,
              errorBuilder: (_, _, _) => missing,
            ),
          );
    final to = r.link ?? (path == null ? null : r.picture);
    return to == null ? child : GestureDetector(onTap: () => widget.onLink(to), child: child);
  }
}
