// What shared mobile code (background watch, fullscreen, the local section) asks of the platform, whichever
// of `rapp/ios` or `rapp/android` is behind it. Which one is used is decided by the entry point, never here.
import 'dart:async';
import 'dart:convert';

import 'embed/session_copy.dart';
import 'ios_channel.dart';
import 'term/attach_source.dart';

/// A system screen rApp itself opens (file picker, share sheet, open-with, Downloads, a browser) hides the
/// Activity without the user leaving the app: [BackgroundWatch] keeps the sessions while this is active
/// (spec §9). iOS never sets it.
mixin SystemUiScope {
  int _open = 0;
  DateTime? _heldUntil;
  final _ended = StreamController<void>.broadcast(sync: true);

  /// Some system screen opened by this app is up (or was opened within its `hold`).
  bool get systemUiActive => _open > 0 || (_heldUntil?.isAfter(DateTime.now()) ?? false);

  /// The last awaited system screen finished (the result is back).
  Stream<void> get systemUiEnded => _ended.stream;

  /// Runs [f] (the call that opens the system screen). A call that returns at once while the screen stays up
  /// (share sheet, open-with) passes [hold], how long to keep counting it after the call returns.
  Future<T> withSystemUi<T>(Future<T> Function() f, {Duration hold = Duration.zero}) async {
    _open++;
    try {
      return await f();
    } finally {
      _open--;
      if (hold > Duration.zero) {
        _heldUntil = DateTime.now().add(hold);
      } else if (_open == 0) {
        _ended.add(null);
      }
    }
  }
}

/// What the shell of a page (reader, copy page or web page; built-in browser spec §6 and §16, reader-toolbar spec §4.3) tells.
/// [id] is the one Dart gave the page.
sealed class PageEvent {
  const PageEvent(this.id);
  final String id;

  /// From a call of the shell; null: it is no page's.
  static PageEvent? of(String method, Object? arguments) {
    final args = arguments is Map ? arguments : const {};
    final id = args['id'];
    if (id is! String) return null;
    return switch (method) {
      'readerOpen' when args['rel'] is String => ReaderOpen(id, args['rel'] as String),
      'readerFailed' => ReaderFailed(id),
      'readerFocused' => ReaderFocused(id),
      'readerFocusOut' => ReaderFocusOut(id, forward: args['forward'] != false),
      'readerPicked' when args['act'] is String => ReaderPicked(id, args['act'] as String, _picked(args['picked'])),
      'pageUrl' when args['url'] is String => PageUrl(id, args['url'] as String),
      'pageFailed' => PageFailed(id),
      'webState' when args['url'] is String => WebState(
        id,
        url: args['url'] as String,
        canBack: args['canBack'] == true,
        canForward: args['canForward'] == true,
      ),
      'webTell' when args['text'] is String => WebTell(id, args['text'] as String),
      _ => null,
    };
  }
}

/// A tapped link to [rel], a path below the document's directory written as in a URL.
class ReaderOpen extends PageEvent {
  const ReaderOpen(super.id, this.rel);
  final String rel;
}

/// The reader cannot be: no web view on this device, its page ended twice, or the copy is not one. The app shows the
/// document its own way.
class ReaderFailed extends PageEvent {
  const ReaderFailed(super.id);
}

/// The reader on Windows has the keyboard: a click in it, or Tab into it (SF-261228-01).
class ReaderFocused extends PageEvent {
  const ReaderFocused(super.id);
}

/// Tab went past the end of the reader on Windows ([forward]; else Shift+Tab before its start): the keyboard is Flutter's
/// again, and the focus goes on from the reader.
class ReaderFocusOut extends PageEvent {
  const ReaderFocusOut(super.id, {required this.forward});
  final bool forward;
}

/// The person tapped [act] (`note`, `mark`, `edit`) in the menu over a selection of the reader (live documents step 2 spec
/// §12.1). [picked]: `quote`, `heading`, `before`, `after` and `para` (`old`, `before`, `after`, or `long`: true for one that
/// is too long to edit); empty when nothing is selected that the document's source has.
class ReaderPicked extends PageEvent {
  const ReaderPicked(super.id, this.act, this.picked);
  final String act;
  final Map<String, dynamic> picked;
}

/// What a page may say of a selection, as JSON.
const _mostPicked = 48 * 1024;

/// The page's own words, looked at once more: anything but what it is to say is nothing.
Map<String, dynamic> _picked(Object? json) {
  if (json is! String || json.length > _mostPicked || utf8.encode(json).length > _mostPicked) return const {};
  final Object? all;
  try {
    all = jsonDecode(json);
  } on FormatException {
    return const {};
  }
  if (all is! Map<String, dynamic>) return const {};
  final para = all['para'];
  bool texts(Map<String, dynamic> m, List<String> names) => names.every((n) => m[n] is String);
  if (!texts(all, const ['quote', 'heading', 'before', 'after'])) return const {};
  if (para is! Map<String, dynamic> || !texts(para, const ['old', 'before', 'after'])) return const {};
  return all;
}

/// A tapped link of a copy page to [url] (an address, not a file).
class PageUrl extends PageEvent {
  const PageUrl(super.id, this.url);
  final String url;
}

/// A copy page or web page cannot be (its web view is gone and did not come back).
class PageFailed extends PageEvent {
  const PageFailed(super.id);
}

/// Where a web page is now: its address and whether it can go back or forward.
class WebState extends PageEvent {
  const WebState(super.id, {required this.url, required this.canBack, required this.canForward});
  final String url;
  final bool canBack;
  final bool canForward;
}

/// A sentence a web page wants the person to read.
class WebTell extends PageEvent {
  const WebTell(super.id, this.text);
  final String text;
}

/// A tapped notification from the runner, handed to [taps]: true when someone heard it, false when nobody listens yet
/// (the runner then keeps it for the push's `taken`).
bool tapHeard(StreamController<Map<String, Object?>> taps, Object? args) {
  if (!taps.hasListener) return false;
  taps.add(args is Map ? {for (final e in args.entries) if (e.key is String) e.key as String: e.value} : const {});
  return true;
}

/// The app's data folder.
abstract class MobilePaths {
  String get dataRoot;
}

/// The answer of `net`: whether one system HTTP request got through (iOS 无线数据 / Android per-app network block).
class MobileNet {
  const MobileNet({required this.ok, this.status = 0, this.error = '', bool? blocked}) : _blockedOverride = blocked;
  final bool ok;
  final int status;
  final String error;
  final bool? _blockedOverride;

  /// Nothing can get out (iOS NSURLErrorNotConnectedToInternet Code=-1009, or Android reporting `blocked: true`
  /// when per-app network access is revoked/absent): the app waits. A timeout or an HTTP error is not this; the
  /// hub then tries on its own.
  bool get blocked => _blockedOverride ?? (!ok && error.contains('Code=-1009'));
}

abstract class MobileChannel {
  Future<MobilePaths> paths();
  Future<String> deviceName();
  Future<String> version();
  Future<MobileNet> net();
  Future<void> openSettings();
  Future<void> keepAwake(bool on);
  Future<void> sessionActive(bool on);
  Future<void> fullscreen(bool on);
  Future<void> beginBackground();
  Future<void> endBackground();
  Future<void> openUrl(String url);

  /// The share sheet for [path] (a file or a folder).
  Future<void> share(String path);

  /// Open [path] with an app that can. None: PlatformException(code: 'no_app'). On iOS this is the system's preview, and
  /// only for a file got from another device (`files/from/` in the data root).
  Future<void> openFile(String path);

  /// The card and the outline of reader [id] now, as JSON (`rapp.beside`). A reader that is gone: nothing. The reader itself
  /// is a platform view, `rapp/reader` (gui/lib/view/reader.dart).
  Future<void> readerBeside(String id, String state);

  /// Opens the panel [panel] (`outline`, `card`) of reader [id], or closes it when it is open; null closes either.
  Future<void> readerPanel(String id, String? panel);

  /// Reader [id] shows [doc] now, in place: only what changed is drawn again and what is being read stays where it is
  /// (live documents spec §6.2). [doc] is JSON as the `doc` it was made with; [words] is JSON for the line that says what
  /// changed out of sight: `{"below":{"one":…,"many":…},"above":{"one":…,"many":…}}`, with {n} in `many` for the number. A
  /// page that cannot: [ReaderFailed]. A reader that is gone: nothing.
  Future<void> readerUpdate(String id, String doc, String words);

  /// The items that the menu over a selection in reader [id] has besides the system's (`act`: `note`, `mark`, `edit`); none:
  /// the menu is the system's own, as before the first call. A tap: [ReaderPicked].
  Future<void> readerMenu(String id, List<({String act, String label})> items);

  /// The notes on the document of reader [id], as JSON for `rapp.notes`: a list of `{key, quote, text, answer?, state, line?}`,
  /// and `{"answered":…,"open":…}`.
  Future<void> readerNotes(String id, String notes, String words);

  /// Reader [id] goes to the note [key]; false when that is nowhere on the page.
  Future<bool> readerGoTo(String id, String key);

  /// The source of a section of the document in reader [id], without the signs of notes (`rapp.section`, live documents step
  /// 3 spec §6.1): the one the selection is in, else the one under the heading nearest the top of the screen; [whole]: the
  /// whole document. `{heading, old, before, after, long?}` as a paragraph that is picked has it (`long`: too long, and
  /// `old` is not given); null when there is none, or the reader is gone.
  Future<Map<String, dynamic>?> readerSection(String id, {bool whole = false});

  /// What the pages' shells tell.
  Stream<PageEvent> get pageEvents;

  /// Page [id] of the web view goes back / forward one step in its history.
  Future<void> pageBack(String id);
  Future<void> pageForward(String id);

  /// The share sheet for the address [url].
  Future<void> shareUrl(String url);

  /// Forgets the data (cookies, storage) of the web pages' store.
  Future<void> clearWebData();

  /// Whether the web pages' store is kept apart, so that logins stay (false: they are forgotten when the last page closes).
  Future<bool> webKeepsLogin();

  /// Lets the user pick attachments for a text terminal from [kind]: the copies made of them, each alone in a directory of
  /// its own. Cancelled, or another picker is open: []. Some could not be had: [PickedPartly]. A failure:
  /// PlatformException.
  Future<List<String>> pickAttachments(AttachKind kind);

  /// Whether there is a camera to take an attachment with.
  Future<bool> hasCamera();

  /// What a text terminal gets of the system clipboard, read now (only when the user pastes); nothing to paste: null. Some of
  /// its files could not be had: as with [pickAttachments].
  Future<SessionCopy?> readClipboardCopy();

  /// Android: moveTaskToBack. iOS: nothing.
  Future<void> moveToBack();

  bool get systemUiActive;
  Stream<void> get systemUiEnded;
  Future<T> withSystemUi<T>(Future<T> Function() f, {Duration hold = Duration.zero});

  /// Whether a hardware keyboard is attached now. A platform without the answer: false.
  Future<bool> hardwareKeyboardAttached();

  /// `pathChanged` (all platforms), `memoryWarning` (iOS, and Android on TRIM_MEMORY_BACKGROUND and worse),
  /// `keyboardChanged` (a hardware keyboard attached or detached), `attachmentsComing` (attach_channel.dart).
  Stream<String> get events;
}

/// The one shared code uses. iOS's by default; main_android.dart swaps in the AndroidChannel first thing.
MobileChannel mobileChannel = iosChannel;
