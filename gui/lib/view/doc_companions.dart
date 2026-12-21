// The card and the outline beside a document (session-resources spec §17), for the Flutter viewer and the reader alike
// (reader-toolbar spec §3.3): what there is, whether a card can be asked for, and asking. Of the session it knows only
// [Beside]. Who shows them listens.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../term/files_api.dart';
import 'beside.dart';
import 'show_copy.dart';

/// How often a card that was asked for is looked for, and how long.
const _lookEvery = Duration(seconds: 5), _lookFor = Duration(minutes: 3);

/// A card or an outline that is here. [old]: the document was changed after it was written; [lines]: each line stays one
/// (a card).
typedef Companion = ({String text, bool old, bool lines});

/// The text of the copy [path], as the viewer reads it: a byte order mark dropped, any line end a `\n`, what is no UTF-8 shown
/// as such. Read at once: at most 2 MB ([viewKindOf]), a few milliseconds.
String readCopy(String path) =>
    const Utf8Decoder(allowMalformed: true).convert(File(path).readAsBytesSync()).replaceAll(RegExp(r'\r\n?'), '\n');

class DocCompanions extends ChangeNotifier {
  /// [file]: the document shown now (a preview may give way to its original). [markdown]: a card can be asked for it.
  /// [tell]: a line for the person. [words]: the language of what it says; null: [phoneWordsNow].
  DocCompanions(this._file, {required this.markdown, required this.tell, this.words});

  final ViewFile Function() _file;
  final bool markdown;
  final void Function(String text) tell;
  /// The language of what it says; null: [phoneWordsNow].
  final PhoneL10n Function()? words;

  PhoneL10n get _w => words?.call() ?? phoneWordsNow;

  Companion? card, toc;

  /// The session is being asked for a card.
  var asking = false;

  /// What came of asking it; null: it was not asked.
  String? said;

  /// The outline that did not come, as it was listed: too big, or gone.
  TermFile? _noToc;

  /// The session has said that there is no card.
  var _noCard = false;

  Timer? _again, _end;
  var _looking = false, _gone = false;

  /// 「生成卡片」 is there: no card, a session to ask, Markdown, and nothing said yet of asking.
  bool get canAsk => _file().beside != null && _noCard && markdown && card == null && said == null;

  void _changed() {
    if (!_gone) notifyListeners();
  }

  /// Asks what there is beside the document, and gets what is not here yet. When that fails nothing is said, and all stays as
  /// it is; but when the session has ended, no card is waited for any more.
  Future<void> look() async {
    final beside = _file().beside;
    if (beside == null || _looking || _gone) return;
    _looking = true;
    try {
      final (:card, :toc) = await beside.look();
      if (_gone) return;
      try {
        await Future.wait([
          if (this.card == null)
            _bring(beside, card, (c) {
              this.card = c;
              _noCard = c == null;
              if (c != null) _stopLooking();
            }),
          if (this.toc == null && toc != _noToc)
            _bring(beside, toc, (c) {
              this.toc = c;
              _noToc = c == null ? toc : null;
            }),
        ]);
      } finally {
        // What came is shown even when the other did not come.
        _changed();
      }
    } on FileError catch (e) {
      if (e.why != 'no session' || _gone || !(_again?.isActive ?? false)) return;
      _stopLooking();
      said = _w.viewSessionEnded;
      _changed();
    } catch (_) {
      // The document is here: that is what was asked for.
    } finally {
      _looking = false;
    }
  }

  /// Gives [keep] what [f] is, or null when there is none: one that is too big, or has gone since, counts as none.
  Future<void> _bring(Beside beside, TermFile? f, void Function(Companion? c) keep) async {
    Companion? c;
    try {
      if (f != null) {
        final path = await beside.fetch(f);
        // A copy has the time of its source.
        DateTime changed(String path) => FileStat.statSync(path).modified;
        c = (text: readCopy(path), old: changed(path).isBefore(changed(_file().path)), lines: isCard(f.path));
      }
    } on FileError catch (e) {
      if (e is! FileTooBig && e.why != 'gone') rethrow;
    }
    if (!_gone) keep(c);
  }

  /// The document was changed just now: what is here was written before that.
  void outdate() {
    Companion? older(Companion? c) => c == null ? null : (text: c.text, old: true, lines: c.lines);
    card = older(card);
    toc = older(toc);
    _changed();
  }

  void _stopLooking() {
    _again?.cancel();
    _end?.cancel();
  }

  /// Asks the session for a card, then looks for it every 5 seconds for 3 minutes.
  Future<void> ask() async {
    final beside = _file().beside;
    if (beside == null || asking || _gone) return;
    final why = beside.whyNotAsk();
    if (why != null) return tell(why);
    asking = true;
    _changed();
    String? refused;
    try {
      await beside.askForCard();
    } on NotAsked catch (e) {
      refused = e.words;
    }
    asking = false;
    if (_gone) return;
    if (refused != null) {
      _changed();
      return tell(refused);
    }
    said = _w.viewCardAsked;
    _changed();
    _again = Timer.periodic(_lookEvery, (_) => look());
    _end = Timer(_lookFor, () {
      _stopLooking();
      said = _w.viewCardNotYet;
      _changed();
    });
  }

  @override
  void dispose() {
    _gone = true;
    _stopLooking();
    super.dispose();
  }
}
