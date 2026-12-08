/// The phone's reading view (V1c Task 13): the terminal's current screen, reflowed into blocks that fit a narrow
/// screen. One column; only the current screen (scrollback is not shown). Its urls and files open by a tap. Tokens only.
library;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';

import '../term/files_api.dart';
import '../term/reflow.dart';
import '../term/term_model.dart';
import '../term/term_select.dart';
import '../ui/tokens.dart';

const double _inset = 16;

class PhoneReadingView extends StatefulWidget {
  const PhoneReadingView(
      {super.key, required this.model, this.top = 0, this.bottom = 0, this.files = const [], this.onOpen});
  final TermModel model;

  /// The files whose writings open, as their device found them.
  final List<TermFile> files;

  /// A tap on a url or a file's writing; null: nothing can be tapped.
  final void Function(TermTarget target)? onOpen;

  /// Room kept at the top (the floating buttons) and the bottom (what covers it: the reply stack, the keyboard, 8c).
  final double top, bottom;

  @override
  State<PhoneReadingView> createState() => _PhoneReadingViewState();
}

class _PhoneReadingViewState extends State<PhoneReadingView> {
  /// One for each url or writing on show. It stays while the words do, so a tap holds when the screen goes on under it.
  final _taps = <String, TapGestureRecognizer>{};

  @override
  void dispose() {
    for (final r in _taps.values) {
      r.dispose();
    }
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(listenable: widget.model, builder: (context, _) => _build(context));
  }

  Widget _build(BuildContext context) {
    final t = RappTokens.of(context);
    final body = Theme.of(context).textTheme.bodyMedium!.copyWith(color: t.text);
    final model = widget.model;
    final blocks = reflowLines(model.screen, wrapped: model.wrapped, cols: model.cols, screenFrom: 0);
    final used = <String>{};
    final children = [
      for (final b in blocks.reversed)
        Padding(padding: const EdgeInsets.only(top: 12), child: _block(b, t, body, used)),
    ];
    _taps.removeWhere((words, r) {
      if (used.contains(words)) return false;
      r.dispose();
      return true;
    });
    // reverse: the newest block sits at the bottom edge and the list grows upward.
    return ListView(
      reverse: true,
      padding: EdgeInsets.fromLTRB(_inset, 12 + widget.top, _inset, 12 + widget.bottom),
      children: children,
    );
  }

  Widget _block(ReadBlock b, RappTokens t, TextStyle body, Set<String> used) {
    switch (b.kind) {
      case ReadKind.raw:
      case ReadKind.tool:
        final style = t.monoOf(body.copyWith(color: b.kind == ReadKind.tool ? t.muted : t.text, fontSize: 13));
        return SingleChildScrollView(
          scrollDirection: Axis.horizontal,
          child: _text(b.text, style, used, softWrap: false),
        );
      case ReadKind.heading:
        return _text(b.text, body.copyWith(fontWeight: FontWeight.w700, fontSize: (body.fontSize ?? 14) + 2), used);
      case ReadKind.meta:
        return _text(b.text, body.copyWith(color: t.muted, fontSize: 13), used);
      case ReadKind.prose:
        return _text(b.text, body, used);
    }
  }

  /// [text] with what opens underlined; its words go into [used].
  Widget _text(String text, TextStyle style, Set<String> used, {bool? softWrap}) {
    final targets = widget.onOpen == null ? const [] : targetsIn(text, files: widget.files);
    if (targets.isEmpty) return Text(text, style: style, softWrap: softWrap);
    final spans = <TextSpan>[];
    var at = 0;
    for (final (:start, :end, :target) in targets) {
      final words = text.substring(start, end);
      used.add(words);
      if (start > at) spans.add(TextSpan(text: text.substring(at, start)));
      spans.add(TextSpan(
        text: words,
        style: const TextStyle(decoration: TextDecoration.underline),
        // The same words open the same thing, wherever they stand.
        recognizer: (_taps[words] ??= TapGestureRecognizer())..onTap = () => widget.onOpen?.call(target),
      ));
      at = end;
    }
    if (at < text.length) spans.add(TextSpan(text: text.substring(at)));
    return Text.rich(TextSpan(children: spans), style: style, softWrap: softWrap);
  }
}
