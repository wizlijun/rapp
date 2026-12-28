// How a file that is here now is shown: what it is, what could run, and who shows it (session-resources spec §6.2, §14,
// §16).
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart' show ValueListenable, visibleForTesting;
import 'package:flutter/services.dart' show PlatformException;

import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../mobile_channel.dart';
import '../platform_caps.dart';
import '../system_open.dart';
import '../term/link_api.dart' show ShareLinkTarget;
import '../ui/resources_state.dart' show hhmm;
import 'beside.dart';
import 'live_doc.dart' show LiveSource;
import 'md_view.dart' show isTooHigh;

/// The last name in [path], of any system.
String nameOf(String path) => path.split(RegExp(r'[/\\]')).last;

/// The service has the same list for files opened on the other device (`RUNS` in `rust/service/src/res/there.rs`): it must
/// follow a change here, and the other way round.
const _runs = {
  'command', 'tool', 'sh', 'bash', 'zsh', 'fish', 'csh', 'ksh', 'app', 'pkg', 'mpkg', 'dmg', 'jar', 'apk', 'exe', 'msi',
  'bat', 'cmd', 'com', 'scr', 'ps1', 'vbs', 'vbe', 'wsf', 'wsh', 'hta', 'lnk', 'url', 'reg', 'cpl', 'pif', 'desktop',
  'appimage', 'run', 'deb', 'rpm', 'scpt', 'scptd', 'applescript', 'workflow', 'terminal', 'webloc', 'inetloc',
  'fileloc', 'action', 'prefpane', 'mobileconfig', 'pl', 'iso', 'sparseimage', 'sparsebundle', 'afploc', 'ftploc',
  'vncloc', 'jnlp', 'webarchive', 'application', 'appref-ms', 'msix', 'msixbundle', 'appx', 'appxbundle', 'appinstaller',
  'msp', 'sct', 'wsc', 'scf', 'settingcontent-ms', 'library-ms', 'search-ms', 'diagcab', 'rdp', 'xll', 'pyc',
  'osascript', 'ipa', 'xpi', 'crx', 'vsix', 'img', 'cdr', 'vhd', 'vhdx', //
};

/// Windows runs these on a double click; elsewhere they open in an editor.
const _runsOnWindows = {'js', 'jse', 'py', 'pyw', 'pyz', 'rb', 'php', 'lua', 'msc', 'chm'};

/// Opening [path] on [os] could run something: it is only shown. [executable]: the file itself says so.
bool runnable(String path, String os, {bool executable = false}) {
  if (executable) return true;
  // Windows takes no dot or blank at the end of a name.
  final name = nameOf(path).replaceFirst(RegExp(r'[. ]+$'), '').toLowerCase();
  final dot = name.lastIndexOf('.');
  if (dot < 0) return false;
  final ext = name.substring(dot + 1);
  return _runs.contains(ext) || (os == 'windows' && _runsOnWindows.contains(ext));
}

/// Where a file is shown: on the viewer's page in one of three ways, as a web page, or by the system; or nothing shows it,
/// and the viewer's page offers to save it.
enum ViewKind { markdown, image, text, html, system, save }

/// Markdown or text of more bytes than this is the system's.
const _maxText = 2 * 1024 * 1024;

const _images = {'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp'};
const _texts = {
  'txt', 'log', 'json', 'yaml', 'yml', 'toml', 'csv', 'rs', 'dart', 'swift', 'kt', 'py', 'js', 'ts', 'go', 'c', 'h', 'cpp',
  'java', 'sh', 'css', 'xml', 'ini', 'conf', 'diff', 'patch', //
};

/// What the system of a phone or tablet shows or plays itself, whatever is inside.
const _systems = {
  'pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx', 'pages', 'numbers', 'key', 'rtf', 'svg', 'heic', 'heif', 'tif',
  'tiff', 'usdz', 'mp3', 'm4a', 'wav', 'aac', 'flac', 'ogg', 'opus', 'aif', 'aiff', 'caf', 'amr', 'mid', 'midi', 'mp4',
  'mov', 'm4v', 'mkv', 'webm', 'avi', '3gp', //
};

/// What a preview is of: a picture, or a video (session-resources spec §18).
enum PreviewKind { image, video }

/// Which files a phone or tablet gets a preview of, by the end of their name in any case. A gif moves, and its preview would
/// not. The same lists as `kind_of` in `rust/conn/src/res/preview.rs`: it must follow a change here, and the other way round.
PreviewKind? previewKindOf(String path) {
  final name = nameOf(path), dot = name.lastIndexOf('.');
  if (dot <= 0) return null;
  return switch (name.substring(dot + 1).toLowerCase()) {
    'png' || 'jpg' || 'jpeg' || 'webp' || 'bmp' || 'heic' => PreviewKind.image,
    'mp4' || 'mov' || 'm4v' => PreviewKind.video,
    _ => null,
  };
}

/// By the name of [path] and its [size] in bytes. What could run ([runnable]) is nobody's to show: ask that first.
ViewKind viewKindOf(String path, int size) {
  final name = nameOf(path).toLowerCase(), dot = name.lastIndexOf('.');
  final ext = dot <= 0 ? null : name.substring(dot + 1);
  if (_images.contains(ext)) return ViewKind.image;
  if (ext == 'html' || ext == 'htm') return ViewKind.html;
  if (size > _maxText) return ViewKind.system;
  if (ext == 'md' || ext == 'markdown') return ViewKind.markdown;
  return ext == null || _texts.contains(ext) ? ViewKind.text : ViewKind.system;
}

/// [viewKindOf] with what is inside looked at (SF-261212-08): a file whose name says nothing is text when it reads as
/// text, and is else to be saved. So is one with no end to its name that does not.
ViewKind shownKindOf(String path) {
  final size = FileStat.statSync(path).size;
  final kind = viewKindOf(path, size);
  final name = nameOf(path).toLowerCase(), dot = name.lastIndexOf('.');
  final ext = dot <= 0 ? null : name.substring(dot + 1);
  // A known end of a name keeps its way; with a NUL it is the system's, which knows UTF-16.
  if (ext != null && (_texts.contains(ext) || ext == 'md' || ext == 'markdown')) {
    return kind == ViewKind.text && _hasNul(path) ? ViewKind.system : kind;
  }
  if (ext != null && (kind == ViewKind.image || kind == ViewKind.html || _systems.contains(ext))) {
    return kind == ViewKind.image || kind == ViewKind.html ? kind : ViewKind.system;
  }
  return size <= _maxText && isPlainText(path) ? ViewKind.text : ViewKind.save;
}

/// A file that was sent here goes to the system as it is, but for one whose name says nothing: that is read on the app's
/// page when it is text, and offered to be saved when it is not.
bool shownByUsWhenSent(String path) {
  final name = nameOf(path).toLowerCase(), dot = name.lastIndexOf('.');
  final ext = dot <= 0 ? null : name.substring(dot + 1);
  if (_texts.contains(ext) || ext == 'md' || ext == 'markdown' || runnable(path, Platform.operatingSystem)) return false;
  final kind = shownKindOf(path);
  return kind == ViewKind.text || kind == ViewKind.save;
}

/// A copy here of a file of another device.
class ViewFile {
  const ViewFile(
      {required this.path,
      required this.source,
      required this.device,
      this.deviceName = '',
      this.staleLine,
      this.beside,
      this.preview,
      this.link,
      this.live});

  /// Of the preview, when there is one: the file itself is not here.
  final String path;

  /// Its path on [device] (an id).
  final String source, device;

  /// What [device] is called; '' when that is not known.
  final String deviceName;

  /// Says that it is a copy from before; null: it is as new as can be.
  final String? staleLine;

  /// Its card and outline; null: there is no session to ask.
  final Beside? beside;

  /// What [path] is a smaller copy of; null: it is the file itself.
  final PreviewOf? preview;

  /// Who makes a link for [source] on its device (分享外链); null: none can be made from here.
  final ShareLinkTarget? link;

  /// Tells how [source] goes on changing on its device; null: nobody does, and the copy stays as it is.
  final LiveSource? live;
}

/// The preview of a picture or video, of [bytes]. The file itself has [orig] bytes and is [width] × [height] (null: not
/// known); [opens]: its device can open it there. [original] gets it.
class PreviewOf {
  const PreviewOf(
      {required this.kind, required this.bytes, this.orig, this.width, this.height, this.opens = false, required this.original});
  final PreviewKind kind;
  final int bytes;
  final int? orig, width, height;
  final bool opens;
  final Original original;
}

/// The file a preview is of, for a person on its page who asks for it.
abstract class Original {
  /// How far it is on its way, or for a while what went wrong; once it is here, null or that it is a copy from before.
  ValueListenable<String?> get note;

  /// Gets it: when more must come than the person allowed without a question, [confirm] is asked first with its size.
  /// Its path here; null when it was stopped, refused at the question, or failed (then [note] says why).
  Future<String?> fetch({required Future<bool> Function(int size) confirm});

  /// Breaks off [fetch], or the wait in [openThere]. Nothing is said.
  void stop();

  /// Has its device open it. What to tell the person; null when the app went to the session that opened it, empty
  /// when it was stopped.
  Future<String?> openThere();
}

/// So much of a file is looked at to tell whether it is text.
const _looked = 8 * 1024;

List<int> _head(String path) {
  final f = File(path).openSync();
  try {
    return f.readSync(_looked);
  } finally {
    f.closeSync();
  }
}

bool _hasNul(String path) {
  try {
    return _head(path).contains(0);
  } on FileSystemException {
    return false; // who shows it says what is wrong
  }
}

/// The first 8 KB of [path] have no NUL and read as UTF-8. One that cannot be read counts as text: who shows it says what
/// is wrong.
bool isPlainText(String path) {
  try {
    final head = _head(path);
    if (head.contains(0)) return false;
    // Not closed, a character cut at the end of what was looked at is let be.
    final read = const Utf8Decoder().startChunkedConversion(StringConversionSink.withCallback((_) {}));
    read.add(head);
    if (head.length < _looked) read.close();
    return true;
  } on FormatException {
    return false;
  } on FileSystemException {
    return true;
  }
}

/// Says from when a copy is. [sent]: its device sent it here. In [words]' language, else [phoneWordsNow].
String gotWords(DateTime at, {bool sent = false, PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  final (month, day, time) = ('${at.month}', '${at.day}', hhmm(at));
  return sent ? w.viewGotSent(month, day, time) : w.viewGotFetched(month, day, time);
}

Future<bool> _hasRunBit(String path) async => (await FileStat.stat(path)).mode & 0x49 != 0;

/// Opens a text that no app has; tests put their own in, so that none opens on the screen.
@visibleForTesting
Future<bool> Function(String path) textEditor = (p) => openInTextEditor(p, os: Platform.operatingSystem);

/// Has this computer's app for it open a file; tests put their own in, so that none opens on the screen.
@visibleForTesting
Future<bool> Function(String path) systemApp = (p) => openWithSystem(p, OpenKind.file);

/// Shows a file in its folder on this computer; tests put their own in.
@visibleForTesting
Future<bool> Function(String path) showInFolder = (p) => revealInFolder(p);

bool _readable(String path) {
  try {
    _head(path);
    return true;
  } on FileSystemException {
    return false;
  }
}

/// Opens [f] on this device: with [showCopy] on a phone or tablet. On a computer Markdown, text and pictures with [view]
/// too (desk-reader), whose page has 「用外部程序打开」 (the reader page on a Mac and a Windows with WebView2, SF-261228-01);
/// what could run is only shown in its folder, and the rest is the system's ([openOutside]): on a computer a web page is
/// the system browser's (built-in browser spec §17.2). Gives what to tell the person about
/// that, if anything, in [words]' language (else [phoneWordsNow]). Never throws.
Future<String?> openCopy(ViewFile f,
    {required Future<void> Function(ViewFile f) view,
    String? os,
    PhoneL10n? words,
    Future<bool> Function(String path)? openLocal,
    Future<bool> Function(String path)? reveal,
    Future<bool> Function(String path)? executable}) async {
  final path = f.path;
  final w = words ?? phoneWordsNow;
  os ??= Platform.operatingSystem;
  try {
    if (caps.systemOpen) {
      await showCopy(f, view: view, os: os);
      return null;
    }
    // A copy never has the bit; the file of a session on this very computer can.
    if (runnable(path, os, executable: os != 'windows' && await (executable ?? _hasRunBit)(path))) {
      await (reveal ?? showInFolder)(path);
      return w.viewRunnable;
    }
    // A picture too high for a phone's page is the page's here all the same: a computer's screen is large.
    if (shownKindOf(path) case ViewKind.markdown || ViewKind.image || ViewKind.text) {
      await view(f);
      return null;
    }
  } catch (_) {
    return w.viewNotOpened;
  }
  return openOutside(path, os: os, words: w, openLocal: openLocal, reveal: reveal);
}

/// Has this computer's app for [path] open it; with none (SF-261212-08), text goes to the text editor and anything else to
/// its folder, to be saved. Gives what to tell the person about that, if anything, in [words]' language (else
/// [phoneWordsNow]). Never throws.
Future<String?> openOutside(String path,
    {String? os,
    PhoneL10n? words,
    Future<bool> Function(String path)? openLocal,
    Future<bool> Function(String path)? reveal}) async {
  final w = words ?? phoneWordsNow;
  os ??= Platform.operatingSystem;
  try {
    if (await (openLocal ?? systemApp)(path)) return null;
    final text = (os == 'macos' || os == 'windows') && File(path).existsSync() && _readable(path) && isPlainText(path);
    if (text && await textEditor(path)) return null;
    return await (reveal ?? showInFolder)(path) ? w.viewRevealed : w.viewNoApp;
  } catch (_) {
    return w.viewNotOpened;
  }
}

/// Shows the copy [f] on this phone or tablet: Markdown, a picture, text or a web page with [view], what the system has
/// for itself by the system, and anything else with [view], whose page offers to save it; the preview of a video with
/// [view] too. What could run is only shared.
Future<void> showCopy(ViewFile f, {required Future<void> Function(ViewFile f) view, String? os}) async {
  if (runnable(f.path, os ?? Platform.operatingSystem)) return mobileChannel.share(f.path);
  // A picture's takes the way of any picture.
  if (f.preview?.kind == PreviewKind.video) return view(f);
  switch (shownKindOf(f.path)) {
    // The system's has all of it, where ours would be a blur.
    case ViewKind.image when await isTooHigh(f.path):
      await openBySystem(f.path);
    case ViewKind.markdown || ViewKind.image || ViewKind.text || ViewKind.html || ViewKind.save:
      await view(f);
    case ViewKind.system:
      await openBySystem(f.path);
  }
}

/// Has an app of this phone or tablet open [path]; with none, the share sheet has it. Other failures: PlatformException.
Future<void> openBySystem(String path, {MobileChannel? channel}) async {
  final ch = channel ?? mobileChannel;
  try {
    await ch.openFile(path);
  } on PlatformException catch (e) {
    if (e.code != 'no_app') rethrow;
    await ch.share(path);
  }
}
