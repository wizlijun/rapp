// What a page knows of a document that can be more than read (live documents step 2 spec §11, §12): what it may do there, its
// notes, and what became of the person's own changes. The hub keeps and sends the changes; here they are only handed to it.
import 'dart:async';
import 'dart:convert';

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';

import '../canvas/canvas_controller.dart' show canvasTime;
import '../hub_client.dart' show HubException;
import '../l10n/phone/phone_l10n.dart';
import '../l10n/words.dart';
import '../ui/alert_marks.dart';
import '../ui/popup_motion.dart';
import '../ui/tokens.dart';
import 'live_doc.dart';
import 'viewer_page.dart' show KeepKeys;

/// The service's numbers (spec §7.1, §9.3): bytes of the old and the new text of an edit together; letters a note is on; and of
/// the note.
const mostEdit = 32 * 1024, mostQuote = 1000, mostNote = 4000;

String? _word(Object? v) => v is String && v.isNotEmpty ? v : null;

/// A follow-up to a note, and what was answered to it.
typedef DocAsk = ({String key, String text, bool open, String? answer});

/// One of the notes on a document, as its device lists it (spec §13.1).
class DocNote {
  const DocNote({
    required this.key,
    required this.question,
    required this.quote,
    required this.text,
    this.line,
    this.state = 'ok',
    this.status = '',
    this.answer,
    this.by,
    this.asks = const [],
    this.done = false,
    this.folded = false,
    this.mark = false,
    this.why,
  });

  static DocNote? fromJson(Object? v) {
    if (v is! Map || v['key'] is! String) return null;
    final answer = v['answer'];
    return DocNote(
      key: v['key'] as String,
      question: v['kind'] == 'question',
      quote: _word(v['quote']) ?? '',
      text: _word(v['text']) ?? '',
      line: v['line'] is int ? v['line'] as int : null,
      state: _word(v['state']) ?? 'ok',
      status: _word(v['status']) ?? '',
      answer: answer is Map ? _word(answer['text']) : null,
      by: answer is Map ? _word(answer['by']) : null,
      asks: [
        for (final a in v['asks'] is List ? v['asks'] as List : const [])
          if (a is Map && a['key'] is String)
            (
              key: a['key'] as String,
              text: _word(a['text']) ?? '',
              open: a['status'] == 'open',
              answer: a['answer'] is Map ? _word((a['answer'] as Map)['text']) : null
            ),
      ],
      done: v['done'] == true,
      folded: v['folded'] == true,
      mark: v['kind'] == 'mark',
      why: _word(v['why']),
    );
  }

  final String key, quote, text;

  /// It wants an answer; else it only says something.
  final bool question;
  final int? line;

  /// `ok`, `dangling` (its words are not in the document any more), `waiting` (not written yet).
  final String state;

  /// `open`, `answered`, `adopted`, `closed`; '' for one that wants no answer.
  final String status;
  final String? answer, by;
  final List<DocAsk> asks;
  final bool done, folded;

  /// Only a highlight, of a document that has them beside it: it says nothing, and nobody has to do anything about it.
  final bool mark;

  /// Why a `waiting` one cannot be written.
  final String? why;

  bool get dangling => state == 'dangling';
  bool get closed => question ? status == 'closed' : folded;

  /// Nobody has to do anything about it.
  bool get settled => mark || closed || (question ? status != 'open' && !asks.any((a) => a.open) : done);

  /// How it stands; null: there is nothing to say of it.
  String? says(PhoneL10n w) {
    if (state == 'waiting') {
      return why == 'fence' || why == 'git' ? notesFileWord(w, why!) : DocWork.whyNotWord(w, why) ?? w.docWaiting;
    }
    if (closed) return w.docClosed;
    if (mark) return w.docHighlight;
    if (!question) return done ? w.docDone : null;
    if (answer == null) return w.docWaitsAnswer;
    return by == null ? w.docAnswered : w.docAnsweredBy(by!);
  }

  /// As the page takes it (gui/pages/src/threads.ts `NoteItem`): what was asked later goes with the answer.
  Map<String, Object?> item(PhoneL10n w) {
    final more = [
      ?answer,
      for (final a in asks) ...['› ${a.text}', a.answer ?? (a.open ? w.docWaitsAnswer : w.docClosed)],
    ].join('\n\n');
    return {
      'key': key, 'quote': quote, 'text': text, 'state': state, //
      'answer': ?(more.isEmpty ? null : more), 'line': ?line, if (mark) 'mark': true, 'says': says(w) ?? '',
    };
  }
}

/// What a person was writing when something else than they closed the sheet: a phone that is unfolded closes all of them.
class DocDraft {
  DocDraft({required this.act, required this.base, required this.quote, this.was, this.choose = false, this.title}) : text = was ?? '';

  /// What is to be sent, all but the words.
  final Map<String, dynamic> act;

  /// The version it is about.
  final String base;

  /// What a note is on; '' for a paragraph.
  final String quote;

  /// What it changes.
  final String? was;

  /// Whether an answer is wanted is asked.
  final bool choose;

  /// What the sheet says it is for; null: as before, a paragraph or a note.
  final String? title;

  String text;
  var question = false;

  bool get isEdit => act['kind'] == 'edit';

  /// [act] with the words.
  Map<String, dynamic> get whole => isEdit
      ? {...act, 'edit': {...act['edit'] as Map, 'new': text}}
      : {...act, 'act': {...act['act'] as Map, if (choose) 'kind': question ? 'question' : 'note', 'text': text}};
}

/// What is wrong with the file that the notes are in.
String notesFileWord(PhoneL10n w, String why) => why == 'fence' ? w.docNotesFence : w.docNotesGit;

/// How the page's hub words are said to the person who wrote something that is not kept.
String notKeptWord(PhoneL10n w, Object e) => e is HubException && e.message == 'queue_full' ? w.docFull : w.docNotSaved;

/// What a tap on a line over the document opens.
enum DocLineTo { none, asks, out, draft, behind }

typedef DocLine = ({String id, String text, bool calm, DocLineTo to});

class DocWork extends ChangeNotifier {
  /// [device]: what its device is called. [id]: the document, among all of them. [base]: the version that the page shows.
  DocWork(this.desk, {required this.device, required this.base, this.id = ''}) {
    _sub = desk.more.listen(_on);
  }

  final DocDesk desk;
  final String device, id;
  final String Function() base;

  /// What was being written in each document, for as long as the app runs.
  static final _drafts = <String, List<DocDraft>>{};
  DocDraft? _open;

  /// The last one that no sheet shows now.
  DocDraft? get draft => _open == null ? _drafts[id]?.lastOrNull : null;

  void begin(DocDraft d) {
    _open = d;
    final all = _drafts[id] ??= [];
    if (!all.contains(d)) all.add(d);
  }

  /// The sheet of [d] is gone. [over]: it was sent, or given up; else it stays for later.
  void end(DocDraft d, {required bool over}) {
    final all = _drafts[id];
    if (over || d.text == (d.was ?? '')) all?.remove(d);
    if (all != null && all.isEmpty) _drafts.remove(id);
    if (_open == d) _open = null;
    if (!_disposed) notifyListeners();
  }
  late final StreamSubscription<DocMore> _sub;

  /// What can be done with the document; null: it is only read, as before there was a desk.
  DocMore? get more => _more;
  DocMore? _more;

  /// Its notes, once they came; null: nobody has said yet.
  List<DocNote>? get notes => _notes;
  List<DocNote>? _notes;

  /// The last asking for the notes brought none, and why.
  bool get notesFailed => _notesFailed;
  var _notesFailed = false;

  var _live = false, _disposed = false, _asking = false, _again = false;

  /// Why the document is not followed there ([LiveDoc.offWhy]); null: it is.
  String? _off;

  /// Nothing gets into the document any more ([LiveDoc.over]).
  var _over = false;

  /// How many conflicts and stuck changes there were before anything waited.
  var _before = (conflicts: 0, stuck: 0);

  /// How many choices were made since: each that is taken is one conflict less.
  var _picks = 0;

  /// Something that waited got to its device just now; the last one to go was given up instead.
  var _saved = false, _dropped = false;
  Timer? _savedFor;
  static const _savedShown = Duration(seconds: 4);

  bool get canWrite => (_more?.write ?? false) && !_over;

  /// How many notes somebody still has to do something about.
  int get openNotes => _notes?.where((n) => !n.settled).length ?? 0;

  void _on(DocMore m) {
    if (_disposed) return;
    final was = _more;
    _more = m;
    if ((was?.waiting ?? 0) == 0) _before = (conflicts: was?.conflicts ?? m.conflicts, stuck: was?.stuck ?? m.stuck);
    // It did not get into the document, whichever of the two is told first.
    if (was != null && m.conflicts > was.conflicts) _saved = false;
    final dropped = _dropped;
    if (was != null && m.waiting != was.waiting) _dropped = false;
    if (!dropped &&
        was != null &&
        was.waiting > 0 &&
        m.waiting == 0 &&
        m.conflicts <= _before.conflicts - _picks &&
        m.stuck <= _before.stuck) {
      _saved = true;
      _savedFor?.cancel();
      _savedFor = Timer(_savedShown, () {
        _saved = false;
        notifyListeners();
      });
    }
    if (m.waiting == 0) _picks = 0;
    _watchHeld();
    if (_notes == null || was == null || was.noteRev != m.noteRev || m.waiting < was.waiting) unawaited(loadNotes());
    notifyListeners();
  }

  /// How the document stands ([LiveDoc]): [live], its device can be asked; [off], why it is not followed there, so that nothing
  /// can be done with it; [over], it is there no more.
  void stood({required bool live, required String? off, bool over = false}) {
    if (_disposed) return;
    final came = live && !_live;
    _live = live;
    // What could not be got while it was away.
    if (came && _notesFailed) unawaited(loadNotes());
    if (_off == off && _over == over) return;
    _off = off;
    _over = over;
    if (_more != null) notifyListeners();
  }

  /// There is more to the page than a document to read.
  bool get active => _more != null && _off == null;

  Future<void> loadNotes() async {
    if (_asking) {
      _again = true;
      return;
    }
    _asking = true;
    do {
      _again = false;
      try {
        final m = await desk.read('notes');
        _notes = [for (final n in m['items'] is List ? m['items'] as List : const []) ?DocNote.fromJson(n)];
        _notesFailed = false;
      } catch (_) {
        _notesFailed = true;
      }
      if (_disposed) return;
    } while (_again);
    _asking = false;
    notifyListeners();
  }

  /// Hands [act] to the hub, on the version that is shown. Throws when it is not kept.
  Future<String> send(Map<String, dynamic> act, {String? base}) async {
    final mid = await desk.send(act, base: base ?? this.base());
    if (act['kind'] == 'pick') _picks++;
    return mid;
  }

  Future<String> note(Map<String, dynamic> act) => send({'kind': 'note', 'act': act});

  /// What is held now: its device is told so again every [holdEvery], until [letGo].
  Map<String, String>? _holding;
  Timer? _holdAgain, _heldFor;
  static const holdEvery = Duration(seconds: 10);

  /// Tells its device that the part of [edit] (`heading`, `old`) is being written here (step 3 spec §6.3); only one that puts
  /// changes together knows of it.
  void hold(Map<Object?, Object?> edit) {
    if (_disposed || !(_more?.merge ?? false)) return;
    letGo();
    final part = {'heading': '${edit['heading'] ?? ''}', 'old': '${edit['old'] ?? ''}'};
    _holding = part;
    desk.hold(part);
    _holdAgain = Timer.periodic(holdEvery, (_) => desk.hold(part));
  }

  /// Nothing is being written here any more.
  void letGo() {
    final part = _holding;
    if (part == null) return;
    _holding = null;
    _holdAgain?.cancel();
    desk.hold(part, off: true);
  }

  /// Something got to the device, or was written for it, that is not of one document.
  void moved() {
    if (!_disposed) notifyListeners();
  }

  Future<void> drop(String mid) {
    _dropped = true;
    return desk.drop(mid);
  }

  /// What stands over the document, what matters most first (spec §12.4).
  List<DocLine> lines(PhoneL10n w) {
    final m = _more;
    if (m == null) return const [];
    // Its words are nowhere else, whatever became of the document.
    final unfinished = draft == null ? null : (id: 'draft', text: w.docDraft, calm: false, to: DocLineTo.draft);
    // Switched off there, only what is still here is worth a word.
    if (_off case final off?) {
      final text = switch (off) { 'off' => w.docEditOff(device), 'old' => w.docOld(device), _ => w.docSavedHere(m.waiting) };
      return [
        ?unfinished,
        if (m.stuck > 0) (id: 'stuck', text: w.docStuck(m.stuck), calm: false, to: DocLineTo.out),
        if (m.waiting > 0) (id: 'waiting', text: text, calm: off != 'off' && off != 'old', to: DocLineTo.out),
      ];
    }
    return [
      ?unfinished,
      if (m.conflicts > 0)
        (id: 'conflicts', text: m.conflicts == 1 ? w.docConflictOne : w.docConflictMany(m.conflicts), calm: false, to: DocLineTo.asks),
      if (m.covered > 0) (id: 'covered', text: w.docCovered, calm: false, to: DocLineTo.asks),
      if (m.redone > 0) (id: 'redone', text: w.docPutBack, calm: true, to: DocLineTo.asks),
      ..._heldLines(w, m),
      ..._movedLines(w, m),
      if (m.stuck > 0) (id: 'stuck', text: w.docStuck(m.stuck), calm: false, to: DocLineTo.out),
      if (m.waiting > 0)
        m.why == 'off'
            ? (id: 'waiting', text: w.docEditOff(device), calm: false, to: DocLineTo.out)
            : (id: 'waiting', text: w.docSavedHere(m.waiting), calm: true, to: DocLineTo.out)
      else if (_saved)
        (id: 'saved', text: m.merged ? w.docSavedMerged(device) : w.docSavedTo(device), calm: true, to: DocLineTo.none),
      if (!m.write && whyNotWord(w, m.why) != null) (id: 'why', text: whyNotWord(w, m.why)!, calm: true, to: DocLineTo.none),
    ];
  }

  /// One that is past is not said any more, whether or not its device says so.
  void _watchHeld() {
    _heldFor?.cancel();
    final now = clock.now().millisecondsSinceEpoch;
    final next = [for (final h in _more?.held ?? const <DocHeld>[]) if (h.until > now) h.until].fold<int?>(null, (a, b) => a == null || b < a ? b : a);
    if (next == null) return;
    _heldFor = Timer(Duration(milliseconds: next - now + 1), () {
      if (_disposed) return;
      notifyListeners();
      _watchHeld();
    });
  }

  /// What other devices are writing in now (step 3 spec §13.2): one line each, until its time is past.
  List<DocLine> _heldLines(PhoneL10n w, DocMore m) {
    final now = clock.now().millisecondsSinceEpoch, me = desk.me;
    return [
      for (final (i, h) in m.held.indexed)
        if (h.until > now && h.by != me)
          (
            id: 'held-$i',
            text: h.heading.isEmpty ? w.docHeldWhole(h.by) : w.docHeld(h.by, h.heading),
            calm: true,
            to: DocLineTo.none,
          ),
    ];
  }

  /// Where it is kept, when another computer is in it (step 3 spec §11.4, §11.5, §13.2): since when it is kept here, what was
  /// changed on the first one afterwards, or that it is kept on another one now.
  List<DocLine> _movedLines(PhoneL10n w, DocMore m) {
    final s = m.switched, behind = s?.behind;
    final to = behind == null ? DocLineTo.none : DocLineTo.behind;
    return [
      if (s != null) (id: 'switched', text: w.docSwitched(device, canvasTime(s.at ~/ 1000, clock.now())), calm: true, to: to),
      if (s != null && behind != null && behind > 0) (id: 'behind', text: w.docBehind(s.name, behind), calm: false, to: to),
      if (m.moved case final moved?) (id: 'moved', text: w.docMovedTo(moved.name), calm: true, to: DocLineTo.none),
    ];
  }

  /// Why the document cannot be written in; null: its device has writing off, or says it another way (Git's marks).
  static String? whyNotWord(PhoneL10n w, String? why) => switch (why) {
        null || 'off' || 'git' => null,
        'vault' => w.docSource,
        'readonly' => w.docReadOnly,
        _ => w.docNotHere,
      };

  @override
  void dispose() {
    letGo();
    _disposed = true;
    _savedFor?.cancel();
    _heldFor?.cancel();
    unawaited(_sub.cancel());
    super.dispose();
  }
}

/// The lines of [work] over the document; [onTap] opens what one leads to.
class DocLines extends StatelessWidget {
  const DocLines(this.work, {super.key, required this.onTap});
  final DocWork work;
  final void Function(DocLineTo to) onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    return ListenableBuilder(
      listenable: work,
      builder: (context, _) => Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        for (final l in work.lines(context.phoneWords))
          InkWell(
            key: Key('doc-line-${l.id}'),
            onTap: l.to == DocLineTo.none ? null : () => onTap(l.to),
            child: ConstrainedBox(
              constraints: BoxConstraints(minHeight: l.to == DocLineTo.none ? 0 : 44),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 8),
                child: Row(children: [
                  Expanded(child: l.calm ? Text(l.text, style: style?.copyWith(color: t.muted)) : alertText(context, l.text, style: style)),
                  if (l.to != DocLineTo.none) Icon(Icons.chevron_right, size: 20, color: t.muted),
                ]),
              ),
            ),
          ),
      ]),
    );
  }
}

/// A sheet for something to write: only its own buttons close it, so that no words are lost to a slip of the finger.
Future<T?> writingSheet<T>(BuildContext context, Widget child) => showModalBottomSheet<T>(
      context: context,
      sheetAnimationStyle: popupMotion(context),
      isScrollControlled: true,
      isDismissible: false,
      enableDrag: false,
      useSafeArea: true,
      backgroundColor: RappTokens.of(context).float.first,
      elevation: 0,
      builder: (_) => PopScope(canPop: false, child: KeepKeys(child: child)),
    );

/// A page over the document: a title, and what [children] are.
class DocSubPage extends StatelessWidget {
  const DocSubPage({super.key, required this.title, required this.children, this.foot});
  final String title;
  final List<Widget> children;
  final Widget? foot;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Scaffold(
      backgroundColor: t.bg,
      appBar: AppBar(backgroundColor: t.bg, foregroundColor: t.text, title: Text(title, style: TextStyle(color: t.text))),
      body: KeepKeys(
        child: SafeArea(
          top: false,
          child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Expanded(child: ListView(padding: const EdgeInsets.all(16), children: children)),
            ?foot,
          ]),
        ),
      ),
    );
  }
}

/// A few words of the document or of somebody, set apart from what the app says.
class DocQuote extends StatelessWidget {
  const DocQuote(this.text, {super.key, this.maxLines});
  final String text;
  final int? maxLines;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Container(
      padding: const EdgeInsets.fromLTRB(12, 6, 8, 6),
      decoration: BoxDecoration(border: Border(left: BorderSide(color: t.muted, width: 3))),
      child: Text(text,
          maxLines: maxLines,
          overflow: maxLines == null ? null : TextOverflow.ellipsis,
          style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text)),
    );
  }
}

int bytesOf(String s) => utf8.encode(s).length;
