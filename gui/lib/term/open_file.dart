// A tap on a file in a terminal: it is got from its device and opened here (session-resources spec §14).
import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../phone/widgets.dart' show phoneTap;
import '../system_open.dart' show openUrl;
import '../ui/controls.dart';
import '../ui/load_row.dart' show memBytes;
import '../ui/tokens.dart' show ControlMetrics;
import '../view/beside.dart';
import '../view/show_copy.dart';
import '../view/viewer_page.dart';
import 'files_api.dart';
import 'get_progress.dart';
import 'term_select.dart' show FileTarget, TermTarget, UrlTarget;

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
      'needs a person' || _notHanded => '这个文件不在清单里了，等一下再点',
      'gone' => '文件已经不在了',
      'denied' => '这个位置的文件不能取',
      'no space' => '本机空间不够',
      'changed' => '文件正在被改写，等一下再点',
      brokenOff => '传到一半断了，再点一次会接着传',
      'offline' => '连不上对方',
      'no session' => '那个终端已经结束',
      _ => '没有取到',
    };

/// Why its device did not open a file.
String _thereWords(String? why) => switch (why) {
      'runnable' => '这个文件能运行，没有在远端打开',
      'no app' => '那台设备上没有能打开它的应用',
      'unknown op' || 'old version' => '对方版本太旧',
      oldService => '本机的 rApp 服务太旧，重启 rApp 再试',
      'not supported' => '那台设备不能打开文件',
      'denied' => '这个位置的文件不能打开',
      'needs a person' || _notHanded || 'gone' || 'offline' || 'no session' => _words(why),
      'failed' => '那台设备上的应用没有打开，再试一次',
      _ => '没有在远端打开',
    };

String _staleWords(GotFile f) {
  final ms = f.at;
  return '${_words(f.why)}，${ms == null ? '这是以前取的' : gotWords(DateTime.fromMillisecondsSinceEpoch(ms))}';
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
    this.ended,
    this.beside,
    this.os,
    this.openLocal,
    this.reveal,
    this.executable,
  });

  final FilesApi api;

  /// The id of the device the session is on.
  final String device;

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

  final _note = ValueNotifier<String?>(null);
  Timer? _noteTimer;

  /// What to show the person: that a file is on its way (a tap on it is [stop]), or for a while what came of it.
  ValueListenable<String?> get note => _note;

  var _busy = false, _disposed = false;

  /// Completed by [stop]: what the open under way waits for is no longer waited for.
  var _stop = Completer<void>();
  bool get _stopped => _stop.isCompleted;
  FileGet? _get;

  /// Of the get under way: its name, how far it is as last told (null: not yet) and how fast; and whether the quiet time is
  /// up, so the note says so.
  var _name = '';
  (int, int)? _far;
  GetRate? _rate;
  var _slow = false;

  /// Counts the opens: an earlier one that still shows its file has no say any more.
  var _opens = 0;

  /// A tap is being worked on.
  bool get fetching => _busy;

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
    try {
      sayIfSlow();
      f = await _unlessStopped(meant(t.written)) ?? f;
      if (_stopped) return;
      try {
        got = await _fetch(f, over);
      } on FileTooBig catch (e) {
        _get = null;
        if (_stopped) return;
        final there = opens() ?? await _opensNow();
        if (_stopped) return;
        slow?.cancel();
        _slow = false;
        _say(null);
        final want = await confirm(TermFile(addr: f.addr, path: f.path, size: e.size), there: there);
        if (_stopped || want == BigFile.cancel) return;
        if (want == BigFile.there) return await _openThere(f, entering, away);
        sayIfSlow();
        got = await _fetch(f, null);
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
    final more = await openCopy(
        ViewFile(path: got.path, source: f.path, device: device, staleLine: stale, beside: beside?.call(f.path)),
        os: os, openLocal: openLocal, reveal: reveal, executable: executable, view: (f) async {
      if (await view(f)) return;
      final told = '${nameOf(f.source)} 取到了，再点一次就打开';
      tell(told);
      away?.call(told);
    });
    if (more != null && n == _opens) _say(stale == null ? more : '$stale；$more');
  }

  /// Has the device open [f], then opens the session of the app that it did with.
  Future<void> _openThere(TermFile f, void Function(String key)? entering, void Function(String told)? away) async {
    _say('正在那台设备上打开…（点这里不等了）', stays: true);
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
    _get?.stop();
    _say(null);
  }

  void dispose() {
    stop();
    _disposed = true;
    _note.dispose();
  }

  /// What [f] gives, or null as soon as it is stopped.
  Future<T?> _unlessStopped<T>(Future<T?> f) => Future.any([f, _stop.future.then((_) => null)]);

  Future<GotFile> _fetch(TermFile f, int? askOver) async {
    try {
      return await _getOnce(f, askOver);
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
    return _getOnce(f, askOver);
  }

  Future<GotFile> _getOnce(TermFile f, int? askOver) async {
    final rate = GetRate(), since = clock.stopwatch()..start();
    _far = null;
    _rate = rate;
    try {
      return await (_get = api.get(device, f.addr, askOver: askOver, refs: true, onProgress: (got, size) {
        // Of a get that is over, or not the one under way.
        if (!_busy || _stopped || !identical(_rate, rate)) return;
        _far = (got, size);
        rate.add(got, since.elapsed);
        if (_slow) _sayGetting();
      })).done;
    } finally {
      ended?.call();
    }
  }

  /// That a file is on its way, and how far it is once that is told.
  void _sayGetting() {
    final far = _far;
    _say('正在取 ${far == null ? '$_name…' : gettingWords(_name, far.$1, far.$2, _rate?.perSecond)}（点这里取消）', stays: true);
  }

  void _say(String? text, {bool stays = false}) {
    if (_disposed) return;
    _noteTimer?.cancel();
    _noteTimer = text == null || stays ? null : Timer(_noteFor, () => _say(null));
    _note.value = text;
  }
}

/// Opens what a person tapped in a terminal: a url, or a file that [opener] gets (null: nobody can), after a question when
/// it is big. [phoneEnter], on the phone only: goes into the session with this key, which is being opened for a file that
/// its device opened.
void openTarget(BuildContext context, TermTarget target, FileOpener? opener, {void Function(String key)? phoneEnter}) {
  switch (target) {
    case UrlTarget(:final url):
      unawaited(openUrl(url));
    case FileTarget():
      if (opener != null) unawaited(_openFile(context, opener, target, phoneEnter));
  }
}

Future<void> _openFile(BuildContext context, FileOpener opener, FileTarget t, void Function(String key)? phoneEnter) {
  // The phone has no hint line. Found now: the page that was tapped on is gone when it is needed.
  final bar = phoneEnter == null ? null : ScaffoldMessenger.maybeOf(context);
  return opener.open(
    t,
    entering: phoneEnter,
    view: (f) async {
      if (!context.mounted) return false;
      await openViewer(context, f);
      return true;
    },
    away: (told) {
      if (bar != null && bar.mounted) bar.showSnackBar(SnackBar(content: Text(told)));
    },
    confirm: (f, {required there}) async {
      if (!context.mounted) return BigFile.cancel;
      return await showDialog<BigFile>(
            context: context,
            builder: (c) {
              void pick(BigFile b) => Navigator.pop(c, b);
              return ControlMetrics(
                minHeight: phoneEnter == null ? null : phoneTap,
                child: AlertDialog(
                  title: Text('${nameOf(f.path)} 有 ${memBytes(f.size ?? 0)}'),
                  // Where they do not fit side by side, the first choice is at the top.
                  actionsOverflowDirection: VerticalDirection.up,
                  actions: [
                    RappButton.quiet(key: const Key('open-file-cancel'), label: '取消', onPressed: () => pick(BigFile.cancel)),
                    if (there) ...[
                      RappButton.secondary(
                          key: const Key('open-file-ok'), label: '仍然下载', onPressed: () => pick(BigFile.download)),
                      RappButton.primary(
                          key: const Key('open-file-there'), label: '在远端打开', onPressed: () => pick(BigFile.there)),
                    ] else
                      RappButton.primary(
                          key: const Key('open-file-ok'), label: '仍然下载', onPressed: () => pick(BigFile.download)),
                  ],
                ),
              );
            },
          ) ??
          BigFile.cancel;
    },
  );
}
