// What a person writes about a document on a phone or tablet: a note on a sentence, or a paragraph anew (live documents step 2
// spec §12.2). A sheet closes only when its words are kept, or when the person gives them up: that is asked once more.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/card_quit.dart' show confirmQuit;
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'doc_work.dart';

/// Asks for a note on [quote]. [save] keeps it (question: an answer is wanted) and throws when it cannot. True once it is kept,
/// false when the person gave it up, null when something else closed the sheet. [text]: one that is there already is changed, and
/// stays what it is; [ask]: another question to one. [now]: what the box begins with; [onText] hears each change.
Future<bool?> writeNote(BuildContext context,
        {required String quote,
        required Future<void> Function(String text, bool question) save,
        String? text,
        bool ask = false,
        (String, bool)? now,
        void Function(String text, bool question)? onText}) =>
    writingSheet<bool>(context, _NoteSheet(quote: quote, save: save, text: text, choose: text == null && !ask, now: now, onText: onText));

/// Has the paragraph [old] written anew. [save] keeps the new one and throws when it cannot. What it gives, [now] and [onText]:
/// as [writeNote]. [title]: what the sheet is for, when it is more than a paragraph (a section, all of it: step 3 spec §6.1).
Future<bool?> editParagraph(BuildContext context,
        {required String old,
        required Future<void> Function(String text) save,
        String? now,
        void Function(String text)? onText,
        String? title}) =>
    writingSheet<bool>(context, _ParagraphSheet(old: old, save: save, now: now, onText: onText, title: title));

/// Has [d] written, and sends it. When something else closes the sheet, [work] keeps what was written.
Future<void> writeDraft(BuildContext context, DocWork work, DocDraft d) async {
  Future<void> send(String text, bool question) async {
    d
      ..text = text
      ..question = question;
    await work.send(d.whole, base: d.base);
    work.end(d, over: true);
  }

  work.begin(d);
  // Others see that it is being written, for as long as the sheet is up (step 3 spec §6.3).
  if (d.isEdit) work.hold(d.act['edit'] as Map);
  final bool? done;
  try {
    done = d.isEdit
        ? await editParagraph(context,
            old: d.was!, now: d.text, onText: (s) => d.text = s, save: (s) => send(s, false), title: d.title)
        : await writeNote(context,
            quote: d.quote,
            text: d.was,
            ask: !d.choose,
            now: (d.text, d.question),
            onText: (s, q) => d
              ..text = s
              ..question = q,
            save: send);
  } finally {
    if (d.isEdit) work.letGo();
  }
  work.end(d, over: done != null);
}

/// What both sheets are: a head, the box, a word when it is not kept, and two buttons.
class _Sheet extends StatelessWidget {
  const _Sheet({required this.title, required this.children, this.foot = const [], required this.said, required this.busy, required this.wrote, required this.onSave});
  final String title;
  final List<Widget> children;

  /// Always in sight, as the buttons are.
  final List<Widget> foot;
  final String? said;
  final bool busy;

  /// There are words in the box that are nowhere else.
  final bool Function() wrote;
  final VoidCallback? onSave;

  Future<void> _cancel(BuildContext context) async {
    final w = context.phoneWords;
    if (wrote() && !await confirmQuit(context, w.docDropAsk, ok: w.docDropOk, cancel: w.docDropKeep)) return;
    if (context.mounted) Navigator.of(context).pop(false);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    return Padding(
      padding: EdgeInsets.fromLTRB(16, 16, 16, 16 + MediaQuery.viewInsetsOf(context).bottom),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(title, style: TextStyle(color: t.text, fontSize: t.textSize + 2, fontWeight: FontWeight.w600)),
        const SizedBox(height: 12),
        // The buttons stay in sight, whatever the keyboard leaves.
        Flexible(
          child: SingleChildScrollView(
            child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: children),
          ),
        ),
        ...foot,
        if (said case final said?)
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: Text(said, key: const Key('doc-write-said'), style: TextStyle(color: t.warn)),
          ),
        const SizedBox(height: 12),
        Row(mainAxisAlignment: MainAxisAlignment.end, children: [
          RappButton.quiet(
              key: const Key('doc-write-cancel'),
              label: context.commonWords.cancel,
              onPressed: busy ? null : () => unawaited(_cancel(context))),
          const SizedBox(width: 8),
          RappButton.primary(key: const Key('doc-write-save'), label: w.docSave, onPressed: busy ? null : onSave),
        ]),
      ]),
    );
  }
}

/// Keeps what is in the box, and says so when it cannot.
mixin _Keeping<T extends StatefulWidget> on State<T> {
  var busy = false;
  String? said;

  Future<void> keep(Future<void> Function() save) async {
    setState(() {
      busy = true;
      said = null;
    });
    final w = context.phoneWords;
    try {
      await save();
    } catch (e) {
      if (!mounted) return;
      return setState(() {
        busy = false;
        said = notKeptWord(w, e);
      });
    }
    if (mounted) Navigator.of(context).pop(true);
  }
}

class _NoteSheet extends StatefulWidget {
  const _NoteSheet({required this.quote, required this.save, required this.text, required this.choose, this.now, this.onText});
  final String quote;
  final Future<void> Function(String text, bool question) save;
  final String? text;

  /// Whether an answer is wanted is asked.
  final bool choose;
  final (String, bool)? now;
  final void Function(String text, bool question)? onText;

  @override
  State<_NoteSheet> createState() => _NoteSheetState();
}

class _NoteSheetState extends State<_NoteSheet> with _Keeping {
  late final _text = TextEditingController(text: widget.now?.$1 ?? widget.text ?? '');
  late var _question = widget.now?.$2 ?? false;

  void _changed() {
    widget.onText?.call(_text.text, _question);
    setState(() {});
  }

  void _ask(bool on) {
    _question = on;
    _changed();
  }

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final text = _text.text.trim();
    final can = text.isNotEmpty && text != widget.text?.trim();
    return _Sheet(
      title: w.docNote,
      said: said,
      busy: busy,
      wrote: () => _text.text.trim() != (widget.text ?? '').trim(),
      onSave: can ? () => keep(() => widget.save(text, _question)) : null,
      foot: [
        if (widget.choose) ...[
          const SizedBox(height: 8),
          RappChoice(
              key: const Key('doc-note-just'), label: w.docJustNote, selected: !_question, onTap: () => _ask(false)),
          RappChoice(
              key: const Key('doc-note-ask'), label: w.docAskAgent, selected: _question, onTap: () => _ask(true)),
        ],
      ],
      children: [
        DocQuote(widget.quote, maxLines: 3),
        const SizedBox(height: 12),
        TextField(
          key: const Key('doc-write-text'),
          controller: _text,
          autofocus: true,
          enabled: !busy,
          minLines: 2,
          maxLines: 6,
          maxLength: mostNote,
          buildCounter: (_, {required currentLength, required isFocused, maxLength}) => null,
          style: TextStyle(color: t.text),
          decoration: InputDecoration(hintText: w.docNoteHint),
          onChanged: (_) => _changed(),
        ),
      ],
    );
  }
}

class _ParagraphSheet extends StatefulWidget {
  const _ParagraphSheet({required this.old, required this.save, this.now, this.onText, this.title});
  final String old;
  final String? title;
  final String? now;
  final void Function(String text)? onText;
  final Future<void> Function(String text) save;

  @override
  State<_ParagraphSheet> createState() => _ParagraphSheetState();
}

class _ParagraphSheetState extends State<_ParagraphSheet> with _Keeping {
  late final _text = TextEditingController(text: widget.now ?? widget.old);

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    final text = _text.text;
    final fits = bytesOf(widget.old) + bytesOf(text) <= mostEdit;
    return _Sheet(
      title: widget.title ?? w.docEditPara,
      said: fits ? said : w.docEditTooLong,
      busy: busy,
      wrote: () => _text.text != widget.old,
      onSave: fits && text != widget.old ? () => keep(() => widget.save(text)) : null,
      children: [
        TextField(
          key: const Key('doc-write-text'),
          controller: _text,
          autofocus: true,
          enabled: !busy,
          minLines: 3,
          maxLines: 12,
          // It is Markdown: signs stay the ones that were typed.
          smartDashesType: SmartDashesType.disabled,
          smartQuotesType: SmartQuotesType.disabled,
          style: TextStyle(color: t.text),
          onChanged: (s) => setState(() => widget.onText?.call(s)),
        ),
      ],
    );
  }
}
