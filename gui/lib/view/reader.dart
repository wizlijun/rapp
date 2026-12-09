// The reader on a phone or tablet: Markdown and text of a copy in the app's own page in the shell's web view (built-in browser
// spec §5.1, §6). Dart reads the document and its card and outline, and hands them over; the shell tells what the person
// tapped. The card and the outline behave as on the Flutter viewer (session-resources spec §17). Of the session it knows only
// [Beside].
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart' show MissingPluginException, PlatformException;
import 'package:flutter/widgets.dart' show BuildContext;

import '../files/came.dart';
import '../mobile_channel.dart';
import '../term/files_api.dart';
import 'beside.dart';
import 'md_view.dart' show copyAt, leadsOut;
import 'show_copy.dart';
import 'viewer_page.dart' show openViewer;

/// How often a card that was asked for is looked for, and how long.
const _lookEvery = Duration(seconds: 5), _lookFor = Duration(minutes: 3);

var _made = 0;

/// The text of the copy [path], as the viewer reads it: a byte order mark dropped, any line end a `\n`, what is no UTF-8 shown
/// as such. Read at once: at most 2 MB ([viewKindOf]), a few milliseconds.
String readCopy(String path) =>
    const Utf8Decoder(allowMalformed: true).convert(File(path).readAsBytesSync()).replaceAll(RegExp(r'\r\n?'), '\n');

/// The extension of [name], in small letters; '' when it has none.
String _extOf(String name) {
  final dot = name.lastIndexOf('.');
  return dot <= 0 ? '' : name.substring(dot + 1).toLowerCase();
}

/// Shows [f], which is Markdown, a picture or text ([viewKindOf]), over everything; done when it is up (the reader) or when
/// the person leaves it (the Flutter viewer). Markdown and text are the reader's (built-in browser spec §10, segment 1);
/// pictures, and what the reader cannot show, the Flutter viewer's.
Future<void> openView(BuildContext context, ViewFile f, {MobileChannel? channel}) async {
  final kind = viewKindOf(f.path, 0);
  if (kind == ViewKind.markdown || kind == ViewKind.text) {
    try {
      return await openReader(f, kind, channel: channel);
    } on PlatformException {
      // The viewer shows it.
    } on MissingPluginException {
      // The same.
    } on FileSystemException {
      // The viewer says what is wrong with it.
    }
  }
  if (context.mounted) await openViewer(context, f);
}

/// Shows [f], Markdown or text ([kind]), in the reader; done once it is up. Its card and outline follow as they come. Throws
/// what the shell throws when it is not up.
Future<void> openReader(ViewFile f, ViewKind kind, {MobileChannel? channel}) async {
  final ch = channel ?? mobileChannel;
  final name = nameOf(f.source);
  final doc = jsonEncode({
    'kind': kind == ViewKind.markdown ? 'markdown' : 'text',
    'name': name,
    'ext': _extOf(name),
    'text': readCopy(f.path),
    // A card keeps its lines, as on the viewer.
    'lines': isCard(f.source),
  });
  final id = 'r${DateTime.now().microsecondsSinceEpoch}-${_made++}';
  final session = ReaderSession._(f, kind, id, ch);
  try {
    await ch.openReader(id, f.path, note: f.staleLine, doc: doc);
  } catch (_) {
    session.close();
    rethrow;
  }
  unawaited(session._look());
}

/// A card or an outline that is here, for the page. [old]: the document was changed after it was written.
typedef _Companion = ({String text, bool old, bool lines});

/// What one reader is about while it is up.
class ReaderSession {
  ReaderSession._(this._file, this._kind, this._id, this._ch) {
    _events = _ch.readerEvents.where((e) => e.id == _id).listen(_on);
  }

  final ViewFile _file;
  final ViewKind _kind;
  final String _id;
  final MobileChannel _ch;
  late final StreamSubscription<ReaderEvent> _events;
  var _closed = false;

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

  String get _dir => File(_file.path).parent.path;

  void _on(ReaderEvent e) {
    switch (e) {
      case ReaderOpen(:final rel):
        unawaited(_follow(rel));
      case ReaderAsk():
        unawaited(_askForCard());
      case ReaderClosed():
        close();
    }
  }

  /// The reader is gone: nothing is looked for any more.
  void close() {
    _closed = true;
    _stopLooking();
    unawaited(_events.cancel());
  }

  /// Tells the page what there is beside the document.
  void _show() {
    if (_closed) return;
    Map<String, Object?>? of(_Companion? c) => c == null ? null : {'text': c.text, 'old': c.old, 'lines': c.lines};
    final canAsk = _file.beside != null && _noCard && _kind == ViewKind.markdown;
    unawaited(_ch
        .readerBeside(
            _id,
            jsonEncode({
              'card': of(_card),
              'toc': of(_toc),
              'ask': canAsk ? (_asking ? 'asking' : 'can') : null,
              'said': _asked,
            }))
        .catchError((_) {}));
  }

  void _tell(String text) {
    if (!_closed) unawaited(_ch.readerTell(_id, text).catchError((_) {}));
  }

  /// Asks what there is beside the document, and gets what is not here yet. When that fails nothing is said, and all stays as
  /// it is; but when the session has ended, no card is waited for any more.
  Future<void> _look() async {
    final beside = _file.beside;
    if (beside == null || _looking || _closed) return;
    _looking = true;
    try {
      final (:card, :toc) = await beside.look();
      if (_closed) return;
      try {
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
      } finally {
        // What came is shown even when the other did not come.
        _show();
      }
    } on FileError catch (e) {
      if (e.why != 'no session' || _closed || !(_again?.isActive ?? false)) return;
      _stopLooking();
      _asked = '那个会话已经结束';
      _show();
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
        c = (text: readCopy(path), old: changed(path).isBefore(changed(_file.path)), lines: isCard(f.path));
      }
    } on FileError catch (e) {
      if (e is! FileTooBig && e.why != 'gone') rethrow;
    }
    if (!_closed) keep(c);
  }

  void _stopLooking() {
    _again?.cancel();
    _end?.cancel();
  }

  Future<void> _askForCard() async {
    final beside = _file.beside;
    if (beside == null || _asking || _closed) return;
    final why = beside.whyNotAsk();
    if (why != null) return _tell(why);
    _asking = true;
    _show();
    String? refused;
    try {
      await beside.askForCard();
    } on NotAsked catch (e) {
      refused = e.words;
    }
    _asking = false;
    if (_closed) return;
    if (refused != null) {
      _show();
      return _tell(refused);
    }
    _asked = '已经请它写了，写好会出现在这里';
    _show();
    _again = Timer.periodic(_lookEvery, (_) => _look());
    _end = Timer(_lookFor, () {
      _stopLooking();
      _asked = '还没有写好，可以去那个会话看看';
      _show();
    });
  }

  /// A copy beside this one: Markdown and text in another reader, what else by [showCopy], a picture by the system's preview
  /// this segment.
  Future<void> _follow(String rel) async {
    final to = copyAt(_dir, rel);
    if (to == null) return _tell(leadsOut(_dir, rel) ? '这里打不开这个链接' : '这个文件没有取来');
    final source = _file.source, sep = source.contains('/') ? '/' : r'\';
    // It need not be from the same time as this one.
    final next = ViewFile(
      path: to.path,
      source: source.substring(0, source.length - nameOf(source).length) + to.below.join(sep),
      device: _file.device,
      staleLine: _file.staleLine == null ? null : gotWords(cameAt(to.path)),
    );
    try {
      await showCopy(next, view: (f) async {
        final kind = viewKindOf(f.path, 0);
        await (kind == ViewKind.image ? _ch.openFile(f.path) : openReader(f, kind, channel: _ch));
      });
    } catch (_) {
      _tell('没有打开');
    }
  }
}
