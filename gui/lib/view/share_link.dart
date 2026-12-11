// 分享外链: from a file's 分享 menu, have the device make a public link, copy it and say until when it works.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../mobile_channel.dart';
import '../pages/share_link_dialog.dart';
import '../platform_caps.dart';
import '../state/share_link_doc.dart';
import '../term/files_api.dart' show FileError, oldService;
import '../term/link_api.dart';
import '../ui/controls.dart' show RappMenuItem, menuAt, showRappMenu;

/// The extensions a link can be made for (the service's list; a Rust test compares).
const linkKinds = {'md', 'markdown', 'html', 'htm', 'jpg', 'jpeg', 'png', 'gif', 'webp', 'svg', 'avif', 'heic', 'heif', 'mp4', 'webm', 'mov'};

bool linkable(String path) {
  final slash = path.lastIndexOf(RegExp(r'[/\\]'));
  final dot = path.lastIndexOf('.');
  if (dot <= slash + 1 || dot == path.length - 1) return false;
  return linkKinds.contains(path.substring(dot + 1).toLowerCase());
}

const _cannot = '这种文件还不能生成链接';

/// What went wrong, in words for the person.
String linkWords(Object e) {
  if (e is! FileError) return '没有生成链接';
  final why = e.why;
  if (e is LinkError && why == 'too big') {
    return '${e.name == null ? '这个文件' : '${e.name} '}太大了：网页最多 25 MB，图片和视频最多 50 MB';
  }
  return switch (why) {
    'unknown op' || 'old version' => '对方的 rApp 要升级才能生成外链',
    'unsupported kind' => _cannot,
    oldService => '本机的 rApp 服务太旧，重启 rApp 再试',
    'bad key' => '分享外链的密钥不对，在中心服务设置里改',
    _ => '没有生成链接',
  };
}

String copiedWords(ShareExpiry e) => e == ShareExpiry.never ? '链接已复制' : '链接已复制，${e.days} 天后失效';

Future<void> shareAsLink(
  BuildContext context,
  ShareLinkTarget target, {
  void Function(String words)? tell,
  Future<void> Function(String url)? shareUrl,
  Future<void> Function(String text)? copy,
}) async {
  final messenger = ScaffoldMessenger.maybeOf(context);
  void say(String words, {SnackBarAction? action}) {
    if (messenger != null) {
      messenger
        ..hideCurrentSnackBar()
        ..showSnackBar(SnackBar(content: Text(words), action: action));
    } else {
      tell?.call(words);
    }
  }

  if (!linkable(target.path)) return say(_cannot);
  if (!target.doc.ready) {
    if (!await showShareLinkDialog(context, target.doc)) return;
  }
  say('正在生成链接…');
  final doClip = copy ?? (String s) => Clipboard.setData(ClipboardData(text: s));
  final share = shareUrl ?? (caps.systemOpen ? mobileChannel.shareUrl : null);
  try {
    final linked = await target.api.link(target.device, term: target.term, path: target.path, settings: target.doc.payload);
    await doClip(linked.url);
    say(
      copiedWords(target.doc.expiry),
      action: share == null ? null : SnackBarAction(label: '分享', onPressed: () => share(linked.url)),
    );
  } catch (e) {
    say(linkWords(e));
  }
}

/// Where [context]'s box is on the screen, for a menu under it; null when it has none.
Rect? boxOf(BuildContext context) {
  final box = context.findRenderObject();
  return box is RenderBox && box.hasSize ? box.localToGlobal(Offset.zero) & box.size : null;
}

/// The 分享 menu: both ways when a link can be made, else [file] at once. [fileLabel] names [file] in the menu.
Future<void> shareMenu(BuildContext context,
    {required Future<void> Function() file, ShareLinkTarget? link, Rect? at, String fileLabel = '分享文件'}) async {
  if (link == null) return file();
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
      RappMenuItem(value: 'file', label: fileLabel, key: const Key('share-file')),
      const RappMenuItem(value: 'link', label: '分享外链', key: Key('share-link')),
    ],
  );
  if (pick == 'file') return file();
  if (pick == 'link' && context.mounted) return shareAsLink(context, link);
}
