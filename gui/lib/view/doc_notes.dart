// The notes on a document (live documents step 2 spec §12.3): what somebody still has to do something about, what is settled,
// and those whose words are not in the document any more.
import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/phone/phone_l10n.dart';
import '../l10n/words.dart';
import '../ui/controls.dart';
import '../ui/say_bar.dart';
import '../ui/tokens.dart';
import 'beside.dart';
import 'doc_edit.dart';
import 'doc_work.dart';

/// What the person left the list for: a note to go to, or one whose words are to be chosen again.
typedef NotePick = ({String key, bool hang});

class DocNotesPage extends StatelessWidget {
  const DocNotesPage(this.work, {super.key, required this.hand, required this.onLine});
  final DocWork work;

  /// Who tells the session that the document came from; null: there is none.
  final NoteHands? hand;
  final void Function(DocLineTo to) onLine;

  Future<void> _do(BuildContext context, Map<String, dynamic> act) async {
    final bar = ScaffoldMessenger.of(context), w = context.phoneWords;
    try {
      await work.note(act);
    } catch (e) {
      sayBar(bar, notKeptWord(w, e));
    }
  }

  Future<void> _hand(BuildContext context, NoteHands to, int n) async {
    final bar = ScaffoldMessenger.of(context), w = context.phoneWords;
    String said;
    try {
      if (to.whyNotHand(n) case final why?) throw NotAsked(why);
      await to.handNotes(n);
      sayBar(bar, w.docHanded);
      return;
    } on NotAsked catch (e) {
      said = e.words;
    }
    // Still of use: the person can give it to somebody else.
    final text = to.handWords(n);
    sayBar(bar, said,
        action: text == null
            ? null
            : SnackBarAction(label: w.docCopySentence, onPressed: () => unawaited(Clipboard.setData(ClipboardData(text: text)))));
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: work,
        builder: (context, _) {
          final t = RappTokens.of(context);
          final w = context.phoneWords;
          final notes = work.notes;
          final muted = TextStyle(color: t.muted);
          final hung = [...?notes?.where((n) => n.dangling && !n.closed)];
          final rest = [...?notes?.where((n) => !hung.contains(n))];
          final open = [...rest.where((n) => !n.settled)], done = [...rest.where((n) => n.settled)];
          final to = hand;
          return DocSubPage(
            title: w.viewDocNotes,
            foot: to == null || open.isEmpty
                ? null
                : Padding(
                    padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
                    child: RappButton.primary(
                        key: const Key('doc-hand'), label: w.docHand, onPressed: () => unawaited(_hand(context, to, open.length))),
                  ),
            children: [
              DocLines(work, onTap: onLine),
              if (work.notesFailed) Text(w.docNotLoaded(work.device), key: const Key('doc-notes-failed'), style: muted),
              if (notes != null && notes.isEmpty)
                Text(work.canWrite ? w.docNotesEmpty : w.docNotesNone, key: const Key('doc-notes-empty'), style: muted),
              for (final (id, title, list) in [
                ('dangling', w.docDangling, hung),
                ('open', w.docGroupOpen, open),
                ('done', w.docGroupDone, done),
              ])
                if (list.isNotEmpty) ...[
                  Padding(
                    padding: const EdgeInsets.only(top: 12, bottom: 4),
                    child: Text(title, key: Key('doc-notes-$id'), style: TextStyle(color: t.text, fontWeight: FontWeight.w600)),
                  ),
                  for (final n in list) _row(context, t, w, n),
                ],
            ],
          );
        },
      );

  Widget _row(BuildContext context, RappTokens t, PhoneL10n w, DocNote n) {
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted);
    final body = Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text);
    final by = n.by;
    final status = n.state == 'waiting'
        ? w.docWaiting
        : n.closed
            ? w.docClosed
            : !n.question
                ? (n.done ? w.docDone : null)
                : n.answer == null
                    ? w.docWaitsAnswer
                    : by == null
                        ? w.docAnswered
                        : w.docAnsweredBy(by);
    void leave({required bool hang}) => Navigator.of(context).pop<NotePick>((key: n.key, hang: hang));
    // One that is not written yet has nothing to be changed.
    final can = work.canWrite && n.state != 'waiting';
    Widget act(String id, String label, VoidCallback onTap) =>
        RappButton.quiet(key: Key('doc-note-$id-${n.key}'), label: label, onPressed: onTap);
    return Padding(
      key: Key('doc-note-${n.key}'),
      padding: const EdgeInsets.symmetric(vertical: 8),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        InkWell(
          key: Key('doc-note-go-${n.key}'),
          onTap: n.dangling ? null : () => leave(hang: false),
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            if (n.quote.isNotEmpty) DocQuote(n.quote, maxLines: 3),
            if (n.text.isNotEmpty) Padding(padding: const EdgeInsets.only(top: 6), child: Text(n.text, style: body)),
            if (status != null) Padding(padding: const EdgeInsets.only(top: 4), child: Text(status, style: small)),
            if (n.answer case final answer?) Padding(padding: const EdgeInsets.only(top: 4), child: Text(answer, style: body)),
            for (final a in n.asks) ...[
              Padding(padding: const EdgeInsets.only(top: 8), child: Text('› ${a.text}', style: body)),
              Padding(padding: const EdgeInsets.only(top: 4), child: a.answer == null ? Text(a.open ? w.docWaitsAnswer : w.docClosed, style: small) : Text(a.answer!, style: body)),
            ],
          ]),
        ),
        if (can)
          Wrap(spacing: 4, children: [
            if (n.closed)
              act('open', w.docReopen, () => _do(context, {'do': 'open', 'key': n.key}))
            else ...[
              if (n.dangling) act('hang', w.docRepick, () => leave(hang: true)),
              if (n.question)
                act('ask', w.docAskMore, () => writeNote(context,
                    quote: n.quote, ask: true, save: (text, _) => work.note({'do': 'ask', 'key': n.key, 'text': text}))),
              act('text', w.docChange, () => writeNote(context,
                  quote: n.quote, text: n.text, save: (text, _) => work.note({'do': 'text', 'key': n.key, 'text': text}))),
              act('close', w.docClose, () => _do(context, {'do': 'close', 'key': n.key})),
            ],
          ]),
      ]),
    );
  }
}
