// A tap on a file in a terminal: it is got from its device and opened here (session-resources spec §14).
import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../l10n/embed/embed_words.dart';
import '../l10n/words.dart';
import '../phone/widgets.dart' show phoneTap;
import '../ui/controls.dart';
import '../ui/load_row.dart' show memBytes;
import '../ui/tokens.dart' show ControlMetrics;
import '../view/beside.dart';
import '../view/live_doc.dart' show LiveSource;
import '../view/show_copy.dart';
import '../view/reader.dart';
import '../view/web_page.dart' show openLink;
import 'files_api.dart';
import 'link_api.dart' show ShareLinkTarget;
import 'folder_page.dart' show openFolder;
import 'get_progress.dart';
import 'term_select.dart' show FileTarget, TermTarget, UrlTarget;
import '../ui/popup_motion.dart';
import '../ui/say_bar.dart';

/// A get this short says nothing (spec §18 一).
const _quietFor = Duration(seconds: 1);

/// How long what came of it is shown.
const _noteFor = Duration(seconds: 5);

/// The longest the question about a big file waits to hear whether its device can open it.
const _listWait = Duration(seconds: 2);

/// What a person wants with a big file: have it opened on its own device, get it all the same, or neither.
enum BigFile { there, download, cancel }

const _notHanded = 'not handed over';

/// Why there is no (new) file, in the app's words.
String _words(String? why) => switch (why) {
      // The device looked on its screen and in the last 2000 rows of the history (SF-261213-35).
      _notHanded => embedNow.openFileNotHanded,
      'needs a person' => embedNow.openFileNotListed,
      'gone' => embedNow.openFileGone,
      'denied' => embedNow.openFileDenied,
      'no space' => embedNow.openFileNoSpace,
      'changed' => embedNow.openFileChanged,
      brokenOff => embedNow.openFileBrokenOff,
      'offline' => embedNow.termSessionPortOffline,
      'no session' => embedNow.termSessionPortTermOver,
      _ => embedNow.openFileFailed,
    };

/// [_words], for 分享外链.
String fileWords(String? why) => _words(why);

/// Why its device did not open a file.
String _thereWords(String? why) => switch (why) {
      'runnable' => embedNow.openFileRunnable,
      'no app' => embedNow.openFileNoApp,
      'unknown op' || 'old version' => embedNow.folderPageOldVersion,
      oldService => embedNow.termSessionPortOldService,
      'not supported' => embedNow.openFileNotSupported,
      'denied' => embedNow.openFileThereDenied,
      'needs a person' || _notHanded || 'gone' || 'offline' || 'no session' => _words(why),
      'failed' => embedNow.openFileThereFailed,
      _ => embedNow.openFileThereNot,
    };

String _staleWords(GotFile f) {
  final ms = f.at;
  return embedNow.openFileStale(
      _words(f.why), ms == null ? embedNow.openFileGotEarlier : gotWords(DateTime.fromMillisecondsSinceEpoch(ms)));
}

/// Gets and opens the files of one session, one at a time.
class FileOpener {
  FileOpener({
    required this.api,
    required this.device,
    required this.meant,
    required this.list,
    required this.askOver,
    required this.opens,
    required this.openApp,
    required this.tell,
    this.deviceName = '',
    this.term,
    this.ended,
    this.beside,
    this.os,
    this.openLocal,
    this.reveal,
    this.executable,
    this.previews = false,
    this.linkOf,
    this.liveOf,
  });

  final FilesApi api;

  /// The id of the device the session is on.
  final String device;

  /// What [device] is called, for the page of a folder of it; empty: nothing to show.
  final String deviceName;

  /// The session's terminal id on [device], as it lists it (`term:pty:<key, else name>`); null: not known.
  final String? term;

  /// The file a writing on the terminal means now; null: nothing newer is known.
  final Future<TermFile?> Function(String written) meant;

  /// Asks for the session's list again; null: no answer.
  final Future<FileList?> Function() list;

  /// When more bytes than this must come for a file, the person is asked first. Read at each tap.
  final int Function() askOver;

  /// The device can open a file itself, as the last list said; null: there was none. False for this very computer.
  final bool? Function() opens;

  /// Opens the session of `app` on [device], which has just opened a file there. Not when the person is no longer where they
  /// tapped: then it gives what they were told instead.
  final String? Function(String app, String name) openApp;

  /// Puts a word where the app speaks to the person wherever they are.
  final void Function(String words) tell;

  /// Told when a get has ended, however it did: what is kept here may be different now.
  final void Function()? ended;

  /// The card and outline of the file that has this path on [device]; null: it can have none.
  final Beside? Function(String source)? beside;

  /// For tests: as in [openCopy].
  final String? os;
  final Future<bool> Function(String path)? openLocal, reveal, executable;

  /// A picture or video is got as a preview first, which its page can get the file itself from (spec §18): on a phone or
  /// tablet.
  final bool previews;

  /// Who makes a link for the file that has this path on [device] (分享外链); null: none can be made.
  final ShareLinkTarget? Function(String source)? linkOf;

  /// Who tells how a file of [device] goes on changing there, for the page that shows it; null: nobody does. On a phone or
  /// tablet.
  final LiveSource? Function(TermFile f)? liveOf;

  final _note = ValueNotifier<String?>(null);
  Timer? _noteTimer;

  /// What to show the person: that a file is on its way (a tap on it is [stop]), or for a while what came of it.
  ValueListenable<String?> get note => _note;

  var _busy = false, _disposed = false;

  /// Completed by [stop]: what the open under way waits for is no longer waited for.
  var _stop = Completer<void>();
  bool get _stopped => _stop.isCompleted;
  FileGet? _get;
  FilePreviewGet? _preview;

  /// Of the get under way: its name, how far it is as last told (null: not yet), how far its preview is made (null: not
  /// told), and how fast it comes; and whether the quiet time is up, so the note says so.
  var _name = '';
  (int, int)? _far, _making;
  GetRate? _rate;
  var _slow = false;

  /// While a get tells how far it is: once a second what came so far counts again, so that a get that stands still says so.
  Timer? _tick;

  /// Counts the opens: an earlier one that still shows its file has no say any more.
  var _opens = 0;

  /// A tap is being worked on.
  bool get fetching => _busy;

  /// What is in the folder at [addr] of [device], one level, for a person who opened it ([FilesApi.listDir]).
  Future<DirListing> listDir(String addr) => api.listDir(device, addr);

  /// Gets the file of [t] and opens it, for a person who tapped it. While one is on its way, another tap does nothing.
  /// When more than [askOver] must come, [confirm] is asked first, with the size the device tells now, and `there`: the
  /// device can open it. Then [entering] is told the key of the session that is opened, or [away] what [openApp] gave.
  /// [view] shows what the app has a page for, on a phone or tablet; false: where it was tapped is gone. Then nothing
  /// opens, and the person is told that the file is here, through [tell] and [away].
  Future<void> open(FileTarget t,
      {required Future<BigFile> Function(TermFile f, {required bool there}) confirm,
      required Future<bool> Function(ViewFile f) view,
      void Function(String key)? entering,
      void Function(String told)? away}) async {
    if (_busy || _disposed) return;
    final n = ++_opens, over = askOver();
    _busy = true;
    _stop = Completer();
    _say(null);
    Timer? slow;
    _name = nameOf(t.file.path);
    void sayIfSlow() => slow = Timer(_quietFor, () {
          if (_stopped) return;
          _slow = true;
          _sayGetting();
        });
    GotFile got;
    var f = t.file;
    var there = false;
    Future<bool>? opensThere;
    try {
      sayIfSlow();
      // One on a folder page is on no screen.
      if (!t.inFolder) f = await _unlessStopped(meant(t.written)) ?? f;
      if (_stopped) return;
      GotPreview? preview;
      if (previews && previewKindOf(f.path) != null) {
        // Asked meanwhile: the preview's page offers to open the file there when its device can.
        opensThere = switch (opens()) { final known? => Future.value(known), null => _opensNow() };
        preview = await _fetch(f, () => _previewOnce(f));
        if (_stopped) return;
        if (preview != null) there = await opensThere;
        if (_stopped) return;
      }
      try {
        got = preview ?? await _fetch(f, () => _getOnce(f, over));
      } on FileTooBig catch (e) {
        _get = null;
        if (_stopped) return;
        final there = opens() ?? await (opensThere ?? _opensNow());
        if (_stopped) return;
        slow?.cancel();
        _slow = false;
        _say(null);
        final want = await confirm(TermFile(addr: f.addr, path: f.path, size: e.size), there: there);
        if (_stopped || want == BigFile.cancel) return;
        if (want == BigFile.there) return await _openThere(f, entering, away);
        sayIfSlow();
        got = await _fetch(f, () => _getOnce(f, null));
      }
    } catch (e) {
      if (!_stopped) _say(_words(e is FileError ? e.why : null));
      return;
    } finally {
      slow?.cancel();
      _slow = false;
      _get = null;
      _busy = false;
    }
    if (_stopped) return;
    // Said before it opens: that can take as long as the app is up (xdg-open).
    final stale = got.stale ? _staleWords(got) : null;
    _say(stale);
    final preview = switch (got) {
      GotPreview p => PreviewOf(
          kind: p.kind,
          bytes: p.bytes,
          orig: p.orig,
          width: p.width,
          height: p.height,
          opens: there,
          original: _Original(this, f, entering)),
      _ => null,
    };
    final more = await openCopy(
        ViewFile(
            path: got.path,
            source: f.path,
            device: device,
            deviceName: deviceName,
            staleLine: stale,
            beside: beside?.call(f.path),
            preview: preview,
            link: linkOf?.call(f.path),
            live: liveOf?.call(f)),
        os: os, openLocal: openLocal, reveal: reveal, executable: executable, view: (f) async {
      if (await view(f)) return;
      final told = embedNow.openFileGotTapAgain(nameOf(f.source));
      tell(told);
      away?.call(told);
    });
    if (more != null && n == _opens) _say(stale == null ? more : '$stale${embedNow.attachStoreSep}$more');
  }

  /// Has the device open [f], then opens the session of the app that it did with.
  Future<void> _openThere(TermFile f, void Function(String key)? entering, void Function(String told)? away) async {
    _say(embedNow.openFileOpeningThereWait, stays: true);
    final ({String app, String name})? by;
    try {
      by = await _unlessStopped(api.openThere(device, f.addr));
    } catch (e) {
      if (!_stopped) _say(_thereWords(e is FileError ? e.why : null));
      return;
    }
    if (_stopped || by == null) return;
    _say(null);
    final told = openApp(by.app, by.name);
    told == null ? entering?.call('$device/${by.app}') : away?.call(told);
  }

  /// Asks the device whether it can open a file; false when it does not say so in time.
  Future<bool> _opensNow() async {
    try {
      return (await _unlessStopped(list().timeout(_listWait)))?.opens ?? false;
    } catch (_) {
      return false;
    }
  }

  /// Breaks off the get, or the wait for the other device: what that does goes on. Nothing is said then. What [note] says
  /// goes.
  void stop() {
    if (_busy && !_stopped) _stop.complete();
    _tick?.cancel();
    _get?.stop();
    _preview?.stop();
    _say(null);
  }

  void dispose() {
    stop();
    _tick?.cancel();
    _disposed = true;
    _note.dispose();
  }

  /// What [f] gives, or null as soon as it is stopped.
  Future<T?> _unlessStopped<T>(Future<T?> f) => Future.any([f, _stop.future.then((_) => null)]);

  /// What [once] gives for [f]; when the device no longer knows [f], once more after it was asked for the list.
  Future<T> _fetch<T>(TermFile f, Future<T> Function() once) async {
    try {
      return await once();
    } on FileError catch (e) {
      _get = null;
      if (_stopped || e.why != _notHanded) rethrow;
      // The other device's service was started anew, maybe: it finds what is on the screen again when it is asked.
      FileList? now;
      try {
        now = await _unlessStopped(list());
      } catch (_) {}
      if (_stopped || now == null || !now.items.any((x) => x.addr == f.addr)) rethrow;
    }
    return once();
  }

  Future<GotFile> _getOnce(TermFile f, int? askOver) async {
    final (:bytes, making: _) = _tracking();
    try {
      return await (_get = api.get(device, f.addr, askOver: askOver, refs: true, onProgress: bytes)).done;
    } finally {
      _tick?.cancel();
      ended?.call();
    }
  }

  /// The preview of [f]; null: get the file itself. Null too when it is stopped.
  Future<GotPreview?> _previewOnce(TermFile f) async {
    final (:bytes, :making) = _tracking();
    try {
      return await _unlessStopped((_preview = api.preview(device, f.addr, onMaking: making, onProgress: bytes)).done);
    } finally {
      _tick?.cancel();
      _preview = null;
      ended?.call();
    }
  }

  /// A get begins: what is told of how far it is goes into the note from now on. The other device tells only when more
  /// came, so while it does not, the time does: speed and time left fall to nothing within 3 s.
  ({void Function(int got, int size) bytes, void Function(int pct, int ahead) making}) _tracking() {
    final rate = GetRate(), since = clock.stopwatch()..start();
    _far = _making = null;
    _rate = rate;
    // Of a get that is over, or not the one under way.
    bool gone() => !_busy || _stopped || !identical(_rate, rate);
    _tick?.cancel();
    _tick = null;
    return (
      bytes: (got, size) {
        if (gone()) return;
        _far = (got, size);
        // From the first line on: only then is there something to count again.
        _tick ??= Timer.periodic(const Duration(seconds: 1), (_) {
          final far = _far;
          if (gone() || far == null) return;
          rate.add(far.$1, since.elapsed);
          if (_slow) _sayGetting();
        });
        rate.add(got, since.elapsed);
        if (_slow) _sayGetting();
      },
      making: (pct, ahead) {
        if (gone()) return;
        _making = (pct, ahead);
        if (_slow) _sayGetting();
      },
    );
  }

  /// That a file is on its way, or its preview being made, and how far it is once that is told.
  void _sayGetting() {
    final far = _far, making = _making;
    if (far == null && making != null) {
      final words = makingWords(_name, making.$1, making.$2);
      // Those of the queue end in brackets of their own.
      return _say(making.$2 > 0 ? words : embedNow.openFileTapToCancel(words), stays: true);
    }
    _say(
        far == null
            ? embedNow.openFileGettingCancel(_name)
            : embedNow.openFileGettingFarCancel(gettingWords(_name, far.$1, far.$2, _rate?.perSecond)),
        stays: true);
  }

  void _say(String? text, {bool stays = false}) {
    if (_disposed) return;
    _noteTimer?.cancel();
    _noteTimer = text == null || stays ? null : Timer(_noteFor, () => _say(null));
    _note.value = text;
  }
}

/// The file a preview is of, got for the person on its page; one get at a time.
class _Original implements Original {
  _Original(this._o, this._f, this._entering);
  final FileOpener _o;
  final TermFile _f;

  /// Told the key of the session that opens it there.
  final void Function(String key)? _entering;

  final _note = ValueNotifier<String?>(null);
  var _stop = Completer<void>();
  bool get _stopped => _stop.isCompleted;
  FileGet? _get;
  var _busy = false;

  /// While the get tells how far it is: as [FileOpener._tick].
  Timer? _tick;

  @override
  ValueListenable<String?> get note => _note;

  Future<T?> _unlessStopped<T>(Future<T?> f) => Future.any([f, _stop.future.then((_) => null)]);

  @override
  Future<String?> fetch({required Future<bool> Function(int size) confirm}) async {
    if (_busy) return null;
    _busy = true;
    _stop = Completer();
    _note.value = embedNow.openFileGetting(nameOf(_f.path));
    try {
      GotFile got;
      try {
        got = await _once(_o.askOver());
      } on FileTooBig catch (e) {
        _get = null;
        _note.value = null;
        if (_stopped || !await confirm(e.size) || _stopped) return null;
        _note.value = embedNow.openFileGetting(nameOf(_f.path));
        got = await _once(null);
      }
      if (_stopped) return null;
      _note.value = got.stale ? _staleWords(got) : null;
      return got.path;
    } catch (e) {
      if (!_stopped) _note.value = _words(e is FileError ? e.why : null);
      return null;
    } finally {
      _get = null;
      _busy = false;
    }
  }

  /// Nothing of what refers to it comes along: it is a picture or a video.
  Future<GotFile> _once(int? askOver) async {
    final rate = GetRate(), since = clock.stopwatch()..start(), name = nameOf(_f.path);
    var on = true;
    (int, int)? far;
    _tick?.cancel();
    _tick = null;
    try {
      return await (_get = _o.api.get(_o.device, _f.addr, askOver: askOver, onProgress: (got, size) {
        if (!on || _stopped) return;
        far = (got, size);
        rate.add(got, since.elapsed);
        _note.value = gettingWords(name, got, size, rate.perSecond);
        // As in [FileOpener._tracking]: from the first line on, one that stands still says so.
        _tick ??= Timer.periodic(const Duration(seconds: 1), (_) {
          final (got, size) = far!;
          if (!on || _stopped) return;
          rate.add(got, since.elapsed);
          _note.value = gettingWords(name, got, size, rate.perSecond);
        });
      })).done;
    } finally {
      _tick?.cancel();
      _tick = null;
      on = false;
      _o.ended?.call();
    }
  }

  @override
  void stop() {
    if (!_stopped) _stop.complete();
    _tick?.cancel();
    _get?.stop();
    _note.value = null;
  }

  @override
  Future<String?> openThere() async {
    _stop = Completer();
    _note.value = embedNow.openFileOpeningThere;
    final ({String app, String name})? by;
    try {
      by = await _unlessStopped(_o.api.openThere(_o.device, _f.addr));
    } catch (e) {
      if (_stopped) return '';
      _note.value = null;
      return _thereWords(e is FileError ? e.why : null);
    }
    if (_stopped || by == null) return '';
    _note.value = null;
    final told = _o.openApp(by.app, by.name);
    if (told == null) _entering?.call('${_o.device}/${by.app}');
    return told;
  }
}

/// Opens what a person tapped in a terminal: a url, the page of a folder, or a file that [opener] gets (null: nobody can),
/// after a question when it is big. [phoneEnter], on the phone only: goes into the session with this key, which is being
/// opened for a file that its device opened. [phone]: laid out for a phone or tablet; by default when [phoneEnter] is given.
void openTarget(BuildContext context, TermTarget target, FileOpener? opener,
    {void Function(String key)? phoneEnter, bool? phone}) {
  switch (target) {
    case UrlTarget(:final url):
      // On a phone or tablet every session is another device's.
      unawaited(openLink(context, url, device: opener?.deviceName ?? '', deviceId: opener?.device, term: opener?.term));
    case FileTarget(:final file) when file.dir:
      if (opener != null) unawaited(openFolder(context, opener, file, phoneEnter: phoneEnter));
    case FileTarget():
      if (opener != null) unawaited(_openFile(context, opener, target, phoneEnter, phone ?? phoneEnter != null));
  }
}

Future<void> _openFile(BuildContext context, FileOpener opener, FileTarget t, void Function(String key)? phoneEnter, bool phone) {
  // The phone has no hint line. Found now: the page that was tapped on is gone when it is needed.
  final bar = phone ? ScaffoldMessenger.maybeOf(context) : null;
  return opener.open(
    t,
    entering: phoneEnter,
    view: (f) async {
      if (!context.mounted) return false;
      await openView(context, f);
      return true;
    },
    away: (told) {
      if (bar != null && bar.mounted) sayBar(bar, told);
    },
    confirm: (f, {required there}) async {
      if (!context.mounted) return BigFile.cancel;
      return await showDialog<BigFile>(
            context: context,
            animationStyle: popupMotion(context),
            builder: (c) {
              void pick(BigFile b) => Navigator.pop(c, b);
              return ControlMetrics(
                minHeight: phone ? phoneTap : null,
                child: AlertDialog(
                  title: Text(c.embedWords.openFileBigTitle(nameOf(f.path), memBytes(f.size ?? 0))),
                  // Where they do not fit side by side, the first choice is at the top.
                  actionsOverflowDirection: VerticalDirection.up,
                  actions: [
                    RappButton.quiet(
                        key: const Key('open-file-cancel'),
                        label: c.commonWords.cancel,
                        onPressed: () => pick(BigFile.cancel)),
                    if (there) ...[
                      RappButton.secondary(
                          key: const Key('open-file-ok'),
                          label: c.embedWords.openFileDownloadAnyway,
                          onPressed: () => pick(BigFile.download)),
                      RappButton.primary(
                          key: const Key('open-file-there'),
                          label: c.embedWords.openFileOpenThere,
                          onPressed: () => pick(BigFile.there)),
                    ] else
                      RappButton.primary(
                          key: const Key('open-file-ok'),
                          label: c.embedWords.openFileDownloadAnyway,
                          onPressed: () => pick(BigFile.download)),
                  ],
                ),
              );
            },
          ) ??
          BigFile.cancel;
    },
  );
}
