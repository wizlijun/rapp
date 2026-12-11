// How a file that is here now is shown: what it is, what could run, and who shows it (session-resources spec §6.2, §14,
// §16).
import 'dart:io';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/services.dart' show PlatformException;

import '../mobile_channel.dart';
import '../platform_caps.dart';
import '../system_open.dart';
import '../term/link_api.dart' show ShareLinkTarget;
import '../ui/resources_state.dart' show hhmm;
import 'beside.dart';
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

/// Where a file is shown: on the viewer's page in one of three ways, as a web page, or by the system.
enum ViewKind { markdown, image, text, html, system }

/// Markdown or text of more bytes than this is the system's.
const _maxText = 2 * 1024 * 1024;

const _images = {'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp'};
const _texts = {
  'txt', 'log', 'json', 'yaml', 'yml', 'toml', 'csv', 'rs', 'dart', 'swift', 'kt', 'py', 'js', 'ts', 'go', 'c', 'h', 'cpp',
  'java', 'sh', 'css', 'xml', 'ini', 'conf', 'diff', 'patch', //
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
      this.link});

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

/// So much of a text is looked at for a NUL, which no text has.
const _looked = 8 * 1024;

bool _hasNul(String path) {
  try {
    final f = File(path).openSync();
    try {
      return f.readSync(_looked).contains(0);
    } finally {
      f.closeSync();
    }
  } on FileSystemException {
    return false; // who shows it says what is wrong
  }
}

/// Says from when a copy is. [sent]: its device sent it here.
String gotWords(DateTime at, {bool sent = false}) => '这是 ${at.month}月${at.day}日 ${hhmm(at)} ${sent ? '送来' : '取'}的';

Future<bool> _hasRunBit(String path) async => (await FileStat.stat(path)).mode & 0x49 != 0;

/// Opens [f] on this device: with [showCopy] on a phone or tablet, by the system on a computer, where what could run is only
/// shown in its folder. Gives what to tell the person about that, if anything. Never throws.
Future<String?> openCopy(ViewFile f,
    {required Future<void> Function(ViewFile f) view,
    String? os,
    Future<bool> Function(String path)? openLocal,
    Future<bool> Function(String path)? reveal,
    Future<bool> Function(String path)? executable}) async {
  final path = f.path;
  os ??= Platform.operatingSystem;
  try {
    if (caps.systemOpen) {
      await showCopy(f, view: view, os: os);
      return null;
    }
    // A copy never has the bit; the file of a session on this very computer can.
    if (runnable(path, os, executable: os != 'windows' && await (executable ?? _hasRunBit)(path))) {
      await (reveal ?? revealInFolder)(path);
      return '这个文件能运行，没有直接打开';
    }
    return await (openLocal?.call(path) ?? openWithSystem(path, OpenKind.file)) ? null : '没有能打开它的应用';
  } catch (_) {
    return '没有打开';
  }
}

/// Shows the copy [f] on this phone or tablet: Markdown, a picture, text or a web page with [view], anything else by the
/// system; the preview of a video with [view] too. What could run is only shared.
Future<void> showCopy(ViewFile f, {required Future<void> Function(ViewFile f) view, String? os}) async {
  if (runnable(f.path, os ?? Platform.operatingSystem)) return mobileChannel.share(f.path);
  // A picture's takes the way of any picture.
  if (f.preview?.kind == PreviewKind.video) return view(f);
  switch (viewKindOf(f.path, FileStat.statSync(f.path).size)) {
    case ViewKind.text when _hasNul(f.path):
      await openBySystem(f.path);
    // The system's has all of it, where ours would be a blur.
    case ViewKind.image when await isTooHigh(f.path):
      await openBySystem(f.path);
    case ViewKind.markdown || ViewKind.image || ViewKind.text || ViewKind.html:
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
