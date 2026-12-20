// 分享外链: from a file's 分享 menu, have the device make a public link, copy it and say until when it works.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../l10n/words.dart';
import '../mobile_channel.dart';
import '../pages/share_link_dialog.dart';
import '../platform_caps.dart';
import '../state/share_link_doc.dart';
import '../term/files_api.dart' show FileError, oldService;
import '../term/link_api.dart';
import '../term/open_file.dart' show fileWords;
import '../ui/controls.dart' show RappMenuItem, menuAt, showRappMenu;
import '../ui/say_bar.dart';

/// The extensions a link can be made for (the service's list; a Rust test compares).
const linkKinds = {'md', 'markdown', 'html', 'htm', 'jpg', 'jpeg', 'png', 'gif', 'webp', 'svg', 'avif', 'heic', 'heif', 'mp4', 'webm', 'mov'};

bool linkable(String path) {
  final slash = path.lastIndexOf(RegExp(r'[/\\]'));
  final dot = path.lastIndexOf('.');
  if (dot <= slash + 1 || dot == path.length - 1) return false;
  return linkKinds.contains(path.substring(dot + 1).toLowerCase());
}

/// What went wrong, in words for the person; in [words]' language, else [phoneWordsNow].
String linkWords(Object e, {PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  if (e is! FileError) return w.viewLinkFailed;
  final why = e.why;
  if (why == 'too big') {
    final name = e is LinkError ? e.name : null;
    return name == null || name.isEmpty ? w.viewLinkTooBig : w.viewLinkTooBigNamed(name);
  }
  return switch (why) {
    'unknown op' || 'old version' => w.viewLinkOldPeer,
    'unsupported kind' => w.viewLinkCannot,
    oldService => w.viewLinkOldService,
    'bad key' => w.viewLinkBadKey,
    'not a worker' => w.viewLinkNotWorker,
    'no worker' => w.viewLinkNoWorker,
    'worker failed' => w.viewLinkWorkerFailed,
    'bad settings' => w.viewLinkBadSettings,
    // A link is not made from a tap: the history is not looked at for it.
    'not handed over' || 'needs a person' => w.viewLinkNotListed,
    'gone' || 'denied' || 'offline' || 'no session' => fileWords(why),
    _ => w.viewLinkFailed,
  };
}

/// In [words]' language, else [phoneWordsNow].
String copiedWords(ShareExpiry e, {PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  return e == ShareExpiry.never ? w.viewLinkCopied : w.viewLinkCopiedExpires(e.days);
}

Future<void> shareAsLink(
  BuildContext context,
  ShareLinkTarget target, {
  void Function(String words)? tell,
  Future<void> Function(String url)? shareUrl,
  Future<void> Function(String text)? copy,
}) async {
  final messenger = ScaffoldMessenger.maybeOf(context);
  final w = context.phoneWords;
  void say(String words, {SnackBarAction? action, bool keep = false, Duration duration = sayPlainFor}) {
    if (messenger != null) {
      sayBar(messenger, words, action: action, keep: keep, duration: duration, replace: true);
    } else {
      tell?.call(words);
    }
  }

  if (!linkable(target.path)) return say(w.viewLinkCannot);
  if (!target.doc.ready) {
    if (!await showShareLinkDialog(context, target.doc)) return;
  }
  // Until the result takes its place: a link may take minutes.
  say(w.viewLinkMaking, duration: const Duration(minutes: 5));
  final doClip = copy ?? (String s) => Clipboard.setData(ClipboardData(text: s));
  final share = shareUrl ?? (caps.systemOpen ? mobileChannel.shareUrl : null);
  final Linked linked;
  try {
    linked = await target.api.link(target.device, term: target.term, path: target.path, settings: target.doc.payload);
  } catch (e) {
    return say(linkWords(e, words: w));
  }
  final action = share == null ? null : SnackBarAction(label: w.viewDocShare, onPressed: () => share(linked.url));
  try {
    await doClip(linked.url);
  } catch (_) {
    // The link is made: show it, so it can still be had; it stays until its × is pressed, for copying out.
    return say(linked.url, action: action, keep: true);
  }
  say(copiedWords(target.doc.expiry, words: w), action: action);
}

/// Where [context]'s box is on the screen, for a menu under it; null when it has none.
Rect? boxOf(BuildContext context) {
  final box = context.findRenderObject();
  return box is RenderBox && box.hasSize ? box.localToGlobal(Offset.zero) & box.size : null;
}

/// The 分享 menu: both ways when a link can be made, else [file] at once. [fileLabel] names [file] in the menu (null: 分享文件).
Future<void> shareMenu(BuildContext context,
    {required Future<void> Function() file, ShareLinkTarget? link, Rect? at, String? fileLabel}) async {
  if (link == null) return file();
  final w = context.phoneWords;
  final size = MediaQuery.sizeOf(context);
  // Under the button, toward the middle of the screen.
  final p = at == null
      ? Offset(size.width - 8, MediaQuery.paddingOf(context).top + kToolbarHeight)
      : at.center.dx > size.width / 2
          ? at.bottomRight
          : at.bottomLeft;
  final pick = await showRappMenu<String>(
    context,
    position: menuAt(context, p),
    items: [
      RappMenuItem(value: 'file', label: fileLabel ?? w.viewShareFile, key: const Key('share-file')),
      RappMenuItem(value: 'link', label: w.viewShareLink, key: const Key('share-link')),
    ],
  );
  if (pick == 'file') return file();
  if (pick == 'link' && context.mounted) return shareAsLink(context, link);
}
