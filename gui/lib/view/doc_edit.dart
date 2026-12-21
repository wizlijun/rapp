// What a person writes about a document on a phone or tablet: a note on a sentence, or a paragraph anew (live documents step 2
// spec §12.2). A sheet closes only when its words are kept, or when the person gives them up.
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';
import 'doc_work.dart';

/// Asks for a note on [quote]. [save] keeps it (question: an answer is wanted) and throws when it cannot. True once it is kept.
/// [text]: one that is there already is changed, and stays what it is; [ask]: another question to one.
Future<bool> writeNote(BuildContext context,
        {required String quote, required Future<void> Function(String text, bool question) save, String? text, bool ask = false}) async =>
    await writingSheet<bool>(context, _NoteSheet(quote: quote, save: save, text: text, choose: text == null && !ask)) ?? false;

/// Has the paragraph [old] written anew. [save] keeps the new one and throws when it cannot. True once it is kept.
Future<bool> editParagraph(BuildContext context, {required String old, required Future<void> Function(String text) save}) async =>
    await writingSheet<bool>(context, _ParagraphSheet(old: old, save: save)) ?? false;

/// What both sheets are: a head, the box, a word when it is not kept, and two buttons.
class _Sheet extends StatelessWidget {
  const _Sheet({required this.title, required this.children, required this.said, required this.busy, required this.onSave});
  final String title;
  final List<Widget> children;
  final String? said;
  final bool busy;
  final VoidCallback? onSave;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords;
    return Padding(
      padding: EdgeInsets.fromLTRB(16, 16, 16, 16 + MediaQuery.viewInsetsOf(context).bottom),
      child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Text(title, style: TextStyle(color: t.text, fontSize: t.textSize + 2, fontWeight: FontWeight.w600)),
        const SizedBox(height: 12),
        ...children,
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
              onPressed: busy ? null : () => Navigator.of(context).pop(false)),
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
  const _NoteSheet({required this.quote, required this.save, required this.text, required this.choose});
  final String quote;
  final Future<void> Function(String text, bool question) save;
  final String? text;

  /// Whether an answer is wanted is asked.
  final bool choose;

  @override
  State<_NoteSheet> createState() => _NoteSheetState();
}

class _NoteSheetState extends State<_NoteSheet> with _Keeping {
  late final _text = TextEditingController(text: widget.text ?? '');
  late var _question = false;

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
      onSave: can ? () => keep(() => widget.save(text, _question)) : null,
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
          onChanged: (_) => setState(() {}),
        ),
        if (widget.choose) ...[
          const SizedBox(height: 8),
          RappChoice(
              key: const Key('doc-note-just'), label: w.docJustNote, selected: !_question, onTap: () => setState(() => _question = false)),
          RappChoice(
              key: const Key('doc-note-ask'), label: w.docAskAgent, selected: _question, onTap: () => setState(() => _question = true)),
        ],
      ],
    );
  }
}

class _ParagraphSheet extends StatefulWidget {
  const _ParagraphSheet({required this.old, required this.save});
  final String old;
  final Future<void> Function(String text) save;

  @override
  State<_ParagraphSheet> createState() => _ParagraphSheetState();
}

class _ParagraphSheetState extends State<_ParagraphSheet> with _Keeping {
  late final _text = TextEditingController(text: widget.old);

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
      title: w.docEditPara,
      said: fits ? said : w.docEditTooLong,
      busy: busy,
      onSave: fits && text != widget.old ? () => keep(() => widget.save(text)) : null,
      children: [
        Flexible(
          child: TextField(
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
            onChanged: (_) => setState(() {}),
          ),
        ),
      ],
    );
  }
}
