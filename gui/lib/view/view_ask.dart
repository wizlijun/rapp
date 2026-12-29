// `rapp view` (rapp-view spec §6): what a program on this computer asked rApp's window to show, handed over by the service
// on the subscription. A file goes the way a file of this computer always does ([openCopy]): Markdown and text in the reader
// (the Flutter viewer where there is none), pictures in the viewer, the rest to the system's app; a web address to the
// browser, which on a computer is the system's (built-in browser spec §17.2). The window comes to the front only for what it
// shows itself. The answer goes back as `view_done`.
import 'dart:async';
import 'dart:io';

import 'package:flutter/widgets.dart';

import '../l10n/phone/phone_now.dart';
import 'reader.dart';
import 'show_copy.dart';
import 'web_page.dart';

/// Where it was shown, the answer's `shown`: the reader, the viewer (both in rApp's window), the browser of a phone or
/// tablet, the system's app or browser, or its folder (no app has it).
const shownReader = 'reader', shownViewer = 'viewer', shownBrowser = 'browser', shownSystem = 'system', shownFolder = 'folder';

/// Where the file [path] is shown on this computer, as [openCopy] would; null: it could run, and is not.
String? shownFor(String path, {String? os}) {
  if (runnable(path, os ?? Platform.operatingSystem)) return null;
  return switch (shownKindOf(path)) {
    ViewKind.markdown || ViewKind.text => readerShows ? shownReader : shownViewer,
    ViewKind.image => shownViewer,
    _ => shownSystem,
  };
}

Map<String, Object?> _failed(String code) => {'ok': false, 'code': code};

/// Shows what [ask] (the service's `view` event: `kind` `file` with `path`, or `url` with `url`) names over [context]'s
/// navigator; [front] first brings the window forward, for what is shown in it. [locked]: the app lock is up, and what was
/// opened shows once it is unlocked. Gives the answer, at once for what is shown in the window (its page stays open).
/// [view] and [outside] are for tests: they show a file in the window, or have the system open it.
Future<Map<String, Object?>> showAsked(BuildContext context, Map<String, dynamic> ask,
    {required Future<void> Function() front,
    bool locked = false,
    Future<void> Function(BuildContext context, ViewFile f)? view,
    Future<String?> Function(ViewFile f)? outside}) async {
  Map<String, Object?> done(String shown) => {'ok': true, 'shown': shown, if (locked) 'locked': true};
  switch (ask['kind']) {
    case 'url':
      final url = ask['url'];
      final uri = url is String ? Uri.tryParse(url) : null;
      if (uri == null || (uri.scheme != 'http' && uri.scheme != 'https')) return _failed('unsupported');
      // On a computer [openLink] hands it to the system's browser, and rApp stays where it is.
      if (browserHere) await front();
      if (!context.mounted) return _failed('failed');
      unawaited(openLink(context, url as String));
      return done(browserHere ? shownBrowser : shownSystem);
    case 'file':
      final path = ask['path'];
      if (path is! String || !File(path).existsSync()) return _failed('not_found');
      final shown = shownFor(path);
      if (shown == null) return _failed('unsupported');
      final f = ViewFile(path: path, source: path, device: thisDeviceId() ?? '');
      if (shown == shownSystem) {
        final told = await (outside ?? ((f) => openCopy(f, view: (_) async {})))(f);
        if (told == null) return done(shownSystem);
        return told == phoneWordsNow.viewRevealed ? done(shownFolder) : _failed('failed');
      }
      await front();
      if (!context.mounted) return _failed('failed');
      final show = view ?? openView;
      // Its page is up until the person leaves it: the answer does not wait for that.
      unawaited(openCopy(f, view: (f) => show(context, f)));
      return done(shown);
    default:
      return _failed('unsupported');
  }
}
