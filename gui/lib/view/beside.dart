// What a device keeps beside a document: the card and the outline that `rapp res card` and `rapp res toc` wrote about it there,
// and how the session it came from is asked for a card (session-resources spec §7, §17).
import 'dart:convert';

import '../hub_client.dart';
import '../l10n/phone/phone_now.dart';
import '../term/files_api.dart';
import '../update.dart' show isNewerVersion;

/// The companions of one document, for the page that shows it.
abstract class Beside {
  /// Those there are now. Throws when that is not known; a [FileError] `no session`: the session has ended.
  Future<({TermFile? card, TermFile? toc})> look();

  /// Gets one of them, as part of the person's opening the document: the path of the copy. Fails with a [FileError].
  Future<String> fetch(TermFile f);

  /// Why the session cannot be asked for a card now, in the app's words; null: it can.
  String? whyNotAsk();

  /// Asks for one, when [whyNotAsk] has nothing against it. It is written later, if at all. Fails with [NotAsked].
  Future<void> askForCard();
}

/// The session did not take the request: [words] tell the person why.
class NotAsked implements Exception {
  const NotAsked(this.words);
  final String words;
  @override
  String toString() => words;
}

/// What the name of a companion has behind that of its document.
const _card = '.card.md', _toc = '.toc.md';

final _drive = RegExp(r'^[A-Za-z]:[\\/]');

/// [path] as programs take it: on Windows one on a drive is listed as `\\?\C:\…`, which many do not.
String _told(String path) {
  final bare = path.startsWith(r'\\?\') ? path.substring(4) : path;
  return _drive.hasMatch(bare) ? bare : path;
}

/// [path] with `/` when it is one of Windows. Elsewhere a backslash is a letter of a name.
String _slashed(String path) {
  final told = _told(path);
  return _drive.hasMatch(told) ? told.replaceAll(r'\', '/') : path;
}

/// How the path of a companion of the document [source] ends, but for [_card] or [_toc]: `place` in
/// `rust/cli/src/res_beside.rs` puts it there.
String _placeOf(String source) {
  final path = _slashed(source);
  return '/files/cards/${_drive.hasMatch(path) ? path.replaceFirst(':', '') : path.replaceFirst('/', '')}';
}

final _companion = RegExp(r'([/\\])files\1cards\1.+\.(card|toc)\.md$');

/// Whether the file with this [path] on its device is itself a card or an outline, by its place: a project may have files with
/// such names.
bool isCompanion(String path) => _companion.hasMatch(path);

/// Whether the file with this [path] on its device is a card, in the same way.
bool isCard(String path) => isCompanion(path) && path.endsWith(_card);

/// Whether the document [source] can have companions. One on a network share of Windows cannot: `store::below` in
/// `rust/conn/src/res/store.rs` has no place for them.
bool canHaveCompanions(String source) => !isCompanion(source) && !_told(source).startsWith(r'\\');

/// The first version with `rapp res card`.
const _cardsSince = '0.15.162';

/// Most bytes a reply takes (`MAX_TEXT` in `rust/term/src/pty/reply.rs`).
const _maxRequest = 3000;

/// To a terminal these are keys, or the end of the line.
final _control = RegExp('[\x00-\x1f\x7f-\x9f\u{2028}\u{2029}]');

/// What an AI tool is told, in one line, to write a card about the document [source]. Throws a [FormatException] when that
/// path cannot be written there.
String cardRequest(String source) {
  final path = "'${_told(source).replaceAll("'", r"'\''")}'";
  final text = '请给 $path 写一张卡片：第一行写结论，全文不超过 100 字、6 行。写好后把卡片内容从标准输入传给这条命令：rapp res card $path';
  if (_control.hasMatch(text) || utf8.encode(text).length > _maxRequest) throw const FormatException();
  return text;
}

/// The companions of the document [source] that session [term] of [device] handed over.
class SessionBeside implements Beside {
  SessionBeside({
    required this.api,
    required this.hub,
    required this.device,
    required this.term,
    required this.source,
    required this.askOver,
    required this.ended,
  });

  final FilesApi api;
  final HubClient hub;
  final String device, term;

  /// Its path on [device], as that lists it: links followed.
  final String source;

  /// More bytes than this do not come.
  final int Function() askOver;

  /// Told when a get has ended, however it did.
  final void Function() ended;

  @override
  Future<({TermFile? card, TermFile? toc})> look() async {
    final FileList? list;
    try {
      list = await api.list(device, term);
    } on HubException catch (e) {
      throw FileError(e.message);
    }
    if (list == null) throw const FileError('old version');
    final items = list.items;
    final place = _placeOf(source);
    TermFile? of(String end) => items.where((f) => f.own && _slashed(f.path).endsWith('$place$end')).firstOrNull;
    return (card: of(_card), toc: of(_toc));
  }

  @override
  Future<String> fetch(TermFile f) async {
    try {
      return (await api.get(device, f.addr, askOver: askOver()).done).path;
    } finally {
      ended();
    }
  }

  TermRow? get _row => hub.termLists[device]?.terms.where((r) => r.id == term && !r.dead).firstOrNull;

  @override
  String? whyNotAsk() {
    final list = hub.termLists[device], row = _row, ps = row?.ps;
    final w = phoneWordsNow;
    if (list == null || list.error != null) return w.viewBesideOffline;
    if (row == null) return w.viewSessionEnded;
    // A shell would run it.
    if (ps == null || row.shell != false || !row.reply) return w.viewBesideNoAiTool;
    // It would be taken for the answer.
    if (ps.state == 'blocked') return w.viewBesideAnswerFirst;
    try {
      cardRequest(source);
    } on FormatException {
      return w.viewBesideBadName;
    }
    return null;
  }

  @override
  Future<void> askForCard() async {
    // As the person saw it: when it is another by the time the version is known, the device refuses.
    final seq = _row!.ps!.seq;
    String? version;
    try {
      // Asked now: what the app remembers can be from before an upgrade.
      version = (await hub.apps(device)).version;
    } on HubException {
      // Not known: the session is asked all the same.
    }
    final w = phoneWordsNow;
    if (version != null && isNewerVersion(_cardsSince, version)) throw NotAsked(w.viewBesideUpgrade(_cardsSince));
    try {
      await hub.replyTerm(device, term, seq: seq, text: cardRequest(source), enter: true);
    } on HubException catch (e) {
      throw NotAsked(switch (e.message) {
        'changed' => w.viewBesideBusy,
        'typed' => w.viewBesideTyped,
        _ => w.viewBesideFailed,
      });
    }
  }
}
